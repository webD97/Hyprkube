use rhai::EvalAltResult;

use crate::scripting::types::form_widgets::FormWidget;

/// A script-defined source of kubeconfigs.
///
/// The user fills in `form`; `build` turns the entered values into a kubeconfig YAML string.
/// The optional `title` turns the values into the display name of the resulting cluster.
/// The optional `section` names the cluster list its clusters are shown in; it defaults to
/// `name`.
#[derive(Clone, Debug)]
pub struct KubeconfigProvider {
    pub name: String,
    pub section: Option<String>,
    pub form: Vec<FormWidget>,
    pub title: Option<rhai::FnPtr>,
    pub build: rhai::FnPtr,
}

impl rhai::CustomType for KubeconfigProvider {
    fn build(mut builder: rhai::TypeBuilder<Self>) {
        builder
            .with_name("KubeconfigProvider")
            .with_fn("KubeconfigProvider", <rhai::Map as TryInto<Self>>::try_into);
    }
}

impl TryFrom<rhai::Map> for KubeconfigProvider {
    type Error = Box<EvalAltResult>;

    fn try_from(mut value: rhai::Map) -> Result<Self, Self::Error> {
        let name = value
            .remove("name")
            .ok_or("KubeconfigProvider: missing `name`")?
            .into_string()
            .map_err(|_| "KubeconfigProvider: `name` must be a string")?;

        if name.trim().is_empty() {
            return Err("KubeconfigProvider: `name` must not be empty".into());
        }

        let section = value
            .remove("section")
            .filter(|v| !v.is_unit())
            .map(|v| {
                v.into_string()
                    .map_err(|_| "KubeconfigProvider: `section` must be a string")
            })
            .transpose()?
            .filter(|s| !s.trim().is_empty());

        let form = value
            .remove("form")
            .map(|form| FormWidget::list_from_dynamic(form, "KubeconfigProvider: `form`"))
            .transpose()?
            .unwrap_or_default();

        let title = value
            .remove("title")
            .map(|v| {
                v.try_cast::<rhai::FnPtr>()
                    .ok_or("KubeconfigProvider: `title` must be a function")
            })
            .transpose()?;

        let build = value
            .remove("build")
            .ok_or("KubeconfigProvider: missing `build`")?
            .try_cast::<rhai::FnPtr>()
            .ok_or("KubeconfigProvider: `build` must be a function")?;

        Ok(Self {
            name,
            section,
            form,
            title,
            build,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::types::form_widgets::{TextArea, WidgetBase};

    fn text_area(key: &str) -> rhai::Dynamic {
        rhai::Dynamic::from(TextArea {
            base: WidgetBase {
                key: key.to_owned(),
                label: key.to_owned(),
                placeholder: None,
                default: None,
                required: true,
            },
            rows: 8,
        })
    }

    #[test]
    pub fn test_all_keys_given() {
        let form: rhai::Array = vec![text_area("kubeconfig")];
        let map = rhai::Map::from_iter([
            ("name".into(), "Paste".into()),
            ("section".into(), "Static".into()),
            ("form".into(), form.into()),
            ("title".into(), rhai::FnPtr::new("t").unwrap().into()),
            ("build".into(), rhai::FnPtr::new("b").unwrap().into()),
        ]);

        let provider: KubeconfigProvider = map.try_into().unwrap();

        assert_eq!("Paste", provider.name);
        assert_eq!(Some("Static"), provider.section.as_deref());
        assert_eq!(1, provider.form.len());
        assert!(provider.title.is_some());
    }

    #[test]
    pub fn test_optional_keys_defaults() {
        let map = rhai::Map::from_iter([
            ("name".into(), "Static".into()),
            ("build".into(), rhai::FnPtr::new("b").unwrap().into()),
        ]);

        let provider: KubeconfigProvider = map.try_into().unwrap();

        assert!(provider.section.is_none());
        assert!(provider.form.is_empty());
        assert!(provider.title.is_none());
    }

    #[test]
    pub fn test_err_on_missing_required_keys() {
        let without_build = rhai::Map::from_iter([("name".into(), "x".into())]);
        let without_name =
            rhai::Map::from_iter([("build".into(), rhai::FnPtr::new("b").unwrap().into())]);

        assert!(TryInto::<KubeconfigProvider>::try_into(without_build).is_err());
        assert!(TryInto::<KubeconfigProvider>::try_into(without_name).is_err());
    }

    #[test]
    pub fn test_err_on_invalid_form() {
        let form: rhai::Array = vec!["not a widget".into()];
        let map = rhai::Map::from_iter([
            ("name".into(), "x".into()),
            ("form".into(), form.into()),
            ("build".into(), rhai::FnPtr::new("b").unwrap().into()),
        ]);

        assert!(TryInto::<KubeconfigProvider>::try_into(map).is_err());
    }
}
