//! Module tree walking: mirrors `module_path!()` and rustc's file lookup for `mod x;`.
use crate::ExtractError;
use crate::clauses;
use kontra_core::ir::{CrateIr, FnIr, Param, Span, TypeIr};
use quote::ToTokens;
use std::path::{Path, PathBuf};

pub(crate) fn read_manifest(dir: &Path) -> Result<(String, PathBuf), ExtractError> {
    let path = dir.join("Cargo.toml");
    let err = |message: String| ExtractError {
        file: path.clone(),
        message,
    };
    let text = std::fs::read_to_string(&path).map_err(|e| err(e.to_string()))?;
    let v: toml::Value = toml::from_str(&text).map_err(|e| err(e.to_string()))?;
    let name = v
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| err("no [package] name".into()))?;
    let lib = v
        .get("lib")
        .and_then(|l| l.get("path"))
        .and_then(toml::Value::as_str)
        .unwrap_or("src/lib.rs");
    if !dir.join(lib).exists() {
        return Err(err(format!("no library target ({lib} missing)")));
    }
    Ok((name.replace('-', "_"), PathBuf::from(lib)))
}

pub(crate) struct Walker<'a> {
    pub workspace_root: &'a Path,
    pub ir: &'a mut CrateIr,
    /// Inherent or trait impls without `#[checked]`: (type name, file).
    pub unchecked_impls: Vec<(String, std::path::PathBuf)>,
}

fn has_attr(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs
        .iter()
        .any(|a| a.path().segments.last().is_some_and(|s| s.ident == name))
}

fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg") && a.parse_args::<syn::Meta>().is_ok_and(|m| requires_test(&m))
    })
}

fn requires_test(meta: &syn::Meta) -> bool {
    match meta {
        syn::Meta::Path(p) => p.is_ident("test"),
        syn::Meta::List(l) if l.path.is_ident("all") => l
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            )
            .is_ok_and(|args| args.iter().any(requires_test)),
        _ => false,
    }
}

fn last_ident(ty: &syn::Type) -> Option<String> {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

impl Walker<'_> {
    pub(crate) fn rel(&self, file: &Path) -> String {
        file.strip_prefix(self.workspace_root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub(crate) fn span(&self, file: &Path, s: proc_macro2::Span) -> Span {
        let lc = s.start();
        Span {
            file: self.rel(file),
            line: u32::try_from(lc.line).unwrap_or(0),
            col: u32::try_from(lc.column + 1).unwrap_or(0),
        }
    }

    /// `is_mod_root`: the file is `lib.rs`/`mod.rs`, so its child modules live next to it.
    pub(crate) fn walk_file(
        &mut self,
        file: &Path,
        module: &str,
        is_mod_root: bool,
    ) -> Result<(), ExtractError> {
        let text = std::fs::read_to_string(file).map_err(|e| ExtractError {
            file: file.into(),
            message: e.to_string(),
        })?;
        let parsed = syn::parse_file(&text).map_err(|e| ExtractError {
            file: file.into(),
            message: e.to_string(),
        })?;
        let parent = file.parent().unwrap_or(Path::new("."));
        let child_dir = if is_mod_root {
            parent.to_path_buf()
        } else {
            parent.join(file.file_stem().unwrap_or_default())
        };
        self.walk_items(&parsed.items, file, module, &child_dir)
    }

    fn walk_items(
        &mut self,
        items: &[syn::Item],
        file: &Path,
        module: &str,
        child_dir: &Path,
    ) -> Result<(), ExtractError> {
        for item in items {
            match item {
                syn::Item::Mod(m) => {
                    if is_cfg_test(&m.attrs) {
                        continue;
                    }
                    if m.attrs.iter().any(|a| a.path().is_ident("path")) {
                        return Err(ExtractError {
                            file: file.into(),
                            message: format!("mod {}: unsupported #[path] attribute", m.ident),
                        });
                    }
                    let sub = format!("{module}::{}", m.ident);
                    if let Some((_, inner)) = &m.content {
                        self.walk_items(inner, file, &sub, &child_dir.join(m.ident.to_string()))?;
                    } else {
                        let flat = child_dir.join(format!("{}.rs", m.ident));
                        let nested = child_dir.join(m.ident.to_string()).join("mod.rs");
                        if flat.exists() {
                            self.walk_file(&flat, &sub, false)?;
                        } else if nested.exists() {
                            self.walk_file(&nested, &sub, true)?;
                        } else {
                            return Err(ExtractError {
                                file: file.into(),
                                message: format!("mod {}: file not found", m.ident),
                            });
                        }
                    }
                }
                syn::Item::Fn(f) => {
                    if is_cfg_test(&f.attrs) {
                        continue;
                    }
                    let path = format!("{module}::{}", f.sig.ident);
                    let fir = self.function(file, &path, &f.attrs, &f.sig, Some(&f.block))?;
                    self.ir.functions.push(fir);
                }
                syn::Item::Struct(s) => {
                    if let Some(a) = s.attrs.iter().find(|a| {
                        a.path()
                            .segments
                            .last()
                            .is_some_and(|x| x.ident == "invariant")
                    }) {
                        let path = format!("{module}::{}", s.ident);
                        let invariants = clauses::invariant_clauses(self, file, &path, a)?;
                        let span = self.span(file, s.ident.span());
                        self.ir.types.push(TypeIr {
                            path,
                            span,
                            invariants,
                        });
                    }
                }
                syn::Item::Impl(imp) => {
                    if is_cfg_test(&imp.attrs) {
                        continue;
                    }
                    let Some(ty) = last_ident(&imp.self_ty) else {
                        continue;
                    };
                    let checked = has_attr(&imp.attrs, "checked");
                    if !checked {
                        self.unchecked_impls.push((ty.clone(), file.into()));
                    }
                    for it in &imp.items {
                        if let syn::ImplItem::Fn(f) = it {
                            let path = format!("{module}::{ty}::{}", f.sig.ident);
                            if checked {
                                let m = kontra_spec::inv_mode(f, imp.trait_.is_some(), &ty);
                                if m != "none" {
                                    self.ir.inv_checks.insert(path.clone(), m.into());
                                }
                            }
                            if !checked && has_attr(&f.attrs, "contract") {
                                return Err(ExtractError {
                                    file: file.into(),
                                    message: format!(
                                        "{path}: #[contract] inside an impl needs #[checked] on the impl"
                                    ),
                                });
                            }
                            let fir =
                                self.function(file, &path, &f.attrs, &f.sig, Some(&f.block))?;
                            self.ir.functions.push(fir);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn function(
        &self,
        file: &Path,
        path: &str,
        attrs: &[syn::Attribute],
        sig: &syn::Signature,
        block: Option<&syn::Block>,
    ) -> Result<FnIr, ExtractError> {
        let params = sig
            .inputs
            .iter()
            .map(|a| match a {
                syn::FnArg::Receiver(r) => Param {
                    name: "self".into(),
                    ty: r.ty.to_token_stream().to_string(),
                },
                syn::FnArg::Typed(t) => Param {
                    name: t.pat.to_token_stream().to_string(),
                    ty: t.ty.to_token_stream().to_string(),
                },
            })
            .collect();
        let ret_ty = match &sig.output {
            syn::ReturnType::Default => None,
            syn::ReturnType::Type(_, t) => Some(t.to_token_stream().to_string()),
        };
        let clauses = match attrs.iter().find(|a| {
            a.path()
                .segments
                .last()
                .is_some_and(|s| s.ident == "contract")
        }) {
            Some(a) => clauses::contract_clauses(self, file, path, a)?,
            None => vec![],
        };
        let callees = block.map(crate::callees::collect).unwrap_or_default();
        Ok(FnIr {
            path: path.to_string(),
            span: self.span(file, sig.ident.span()),
            params,
            ret_ty,
            clauses,
            callees,
            is_pure: has_attr(attrs, "pure"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::is_cfg_test;

    fn attrs(src: &str) -> Vec<syn::Attribute> {
        let item: syn::ItemFn = syn::parse_str(&format!("{src} fn f() {{}}")).unwrap();
        item.attrs
    }

    #[test]
    fn only_cfgs_that_require_test_are_test_only() {
        assert!(is_cfg_test(&attrs("#[cfg(test)]")));
        assert!(is_cfg_test(&attrs("#[cfg(all(test, feature = \"x\"))]")));
        assert!(!is_cfg_test(&attrs("#[cfg(not(test))]")));
        assert!(!is_cfg_test(&attrs("#[cfg(any(test, feature = \"x\"))]")));
        assert!(!is_cfg_test(&attrs("#[cfg(feature = \"testing\")]")));
        assert!(!is_cfg_test(&attrs("#[cfg(not(feature = \"attest\"))]")));
    }
}
