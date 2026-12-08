//! Generic form widgets that scripts can use to describe user input.
//!
//! A scripting feature that needs input from the user accepts a list of [`FormWidget`]s from
//! its script, sends them to the frontend (which renders them as a form) and receives the
//! entered [`FormValues`] back. The values are checked with [`FormValues::validate`] and
//! handed to script closures via [`FormValues::to_rhai_map`].
//!
//! Nothing in here is specific to a single scripting feature.

mod text_area;
mod text_input;
mod widget_base;

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

pub use text_area::*;
pub use text_input::*;
pub use widget_base::*;

/// Registers all form widget constructors (`TextInput(#{...})`, `TextArea(#{...})`, ...)
/// with the given engine.
pub fn register_form_widgets(engine: &mut rhai::Engine) {
    engine.build_type::<TextInput>().build_type::<TextArea>();
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FormWidget {
    TextInput(TextInput),
    TextArea(TextArea),
}

impl FormWidget {
    pub fn base(&self) -> &WidgetBase {
        match self {
            FormWidget::TextInput(w) => &w.base,
            FormWidget::TextArea(w) => &w.base,
        }
    }

    /// Converts a list of widgets as returned by a script (e.g. `[TextInput(#{...}), ...]`).
    /// Rejects anything that isn't a widget as well as duplicate keys.
    pub fn list_from_dynamic(
        value: rhai::Dynamic,
        context: &str,
    ) -> Result<Vec<Self>, Box<rhai::EvalAltResult>> {
        let array = value
            .try_cast::<rhai::Array>()
            .ok_or_else(|| format!("{context}: must be an array of form widgets"))?;

        let widgets = array
            .into_iter()
            .map(|item| Self::try_from(item).map_err(|e| format!("{context}: {e}")))
            .collect::<Result<Vec<_>, _>>()?;

        let mut keys = HashSet::new();
        for widget in &widgets {
            if !keys.insert(&widget.base().key) {
                return Err(format!(
                    "{context}: duplicate form widget key `{}`",
                    widget.base().key
                )
                .into());
            }
        }

        Ok(widgets)
    }
}

impl TryFrom<rhai::Dynamic> for FormWidget {
    type Error = String;

    fn try_from(value: rhai::Dynamic) -> Result<Self, Self::Error> {
        let type_name = value.type_name();

        if value.is::<TextInput>() {
            return Ok(Self::TextInput(value.cast()));
        }

        if value.is::<TextArea>() {
            return Ok(Self::TextArea(value.cast()));
        }

        Err(format!("expected a form widget, got `{type_name}`"))
    }
}

/// Values entered into a form, keyed by [`WidgetBase::key`].
///
/// Stored as JSON values so that future non-text widgets don't require a migration of
/// persisted values.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(transparent)]
pub struct FormValues(BTreeMap<String, serde_json::Value>);

impl FormValues {
    /// The trimmed text entered for `key`; `None` if absent, blank or not text.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.0
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Checks that the values fit the given widgets: no unknown keys, all required values
    /// present and non-blank, and every value of the type its widget produces.
    pub fn validate(&self, widgets: &[FormWidget]) -> Result<(), FormValidationError> {
        for key in self.0.keys() {
            if !widgets.iter().any(|w| &w.base().key == key) {
                return Err(FormValidationError::UnknownKey(key.to_owned()));
            }
        }

        for widget in widgets {
            let base = widget.base();

            match (widget, self.0.get(&base.key)) {
                (_, None | Some(serde_json::Value::Null)) if base.required => {
                    return Err(FormValidationError::Missing(base.label.to_owned()));
                }
                (_, None | Some(serde_json::Value::Null)) => {}
                (
                    FormWidget::TextInput(_) | FormWidget::TextArea(_),
                    Some(serde_json::Value::String(s)),
                ) => {
                    if base.required && s.trim().is_empty() {
                        return Err(FormValidationError::Missing(base.label.to_owned()));
                    }
                }
                (FormWidget::TextInput(_) | FormWidget::TextArea(_), Some(_)) => {
                    return Err(FormValidationError::WrongType {
                        label: base.label.to_owned(),
                        expected: "text",
                    });
                }
            }
        }

        Ok(())
    }

    /// Builds the map passed to script closures. Contains exactly one entry per widget;
    /// absent optional values fall back to the widget's default, or an empty string.
    pub fn to_rhai_map(
        &self,
        widgets: &[FormWidget],
    ) -> Result<rhai::Map, Box<rhai::EvalAltResult>> {
        widgets
            .iter()
            .map(|widget| {
                let base = widget.base();
                let value = match self.0.get(&base.key) {
                    Some(value) if !value.is_null() => rhai::serde::to_dynamic(value)?,
                    _ => base.default.clone().unwrap_or_default().into(),
                };

                Ok((base.key.as_str().into(), value))
            })
            .collect()
    }
}

impl<K: Into<String>, V: Into<serde_json::Value>> FromIterator<(K, V)> for FormValues {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        Self(
            iter.into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        )
    }
}

#[derive(thiserror::Error, Debug, PartialEq)]
pub enum FormValidationError {
    #[error("Unknown form field `{0}`")]
    UnknownKey(String),

    #[error("`{0}` is required")]
    Missing(String),

    #[error("`{label}` must be {expected}")]
    WrongType {
        label: String,
        expected: &'static str,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_input(key: &str, required: bool, default: Option<&str>) -> FormWidget {
        FormWidget::TextInput(TextInput {
            base: WidgetBase {
                key: key.to_owned(),
                label: key.to_uppercase(),
                placeholder: None,
                default: default.map(str::to_owned),
                required,
            },
        })
    }

    #[test]
    fn test_serializes_with_type_tag() {
        let json = serde_json::to_value(text_input("region", true, None)).unwrap();

        assert_eq!("textInput", json["type"]);
        assert_eq!("region", json["key"]);
        assert_eq!(true, json["required"]);
    }

    #[test]
    fn test_validate_accepts_complete_values() {
        let widgets = [text_input("a", true, None), text_input("b", false, None)];
        let values = FormValues::from_iter([("a", "x")]);

        assert_eq!(Ok(()), values.validate(&widgets));
    }

    #[test]
    fn test_validate_rejects_missing_or_blank_required() {
        let widgets = [text_input("a", true, None)];

        assert_eq!(
            Err(FormValidationError::Missing("A".into())),
            FormValues::default().validate(&widgets)
        );
        assert_eq!(
            Err(FormValidationError::Missing("A".into())),
            FormValues::from_iter([("a", "  ")]).validate(&widgets)
        );
    }

    #[test]
    fn test_validate_rejects_unknown_keys_and_wrong_types() {
        let widgets = [text_input("a", true, None)];

        assert_eq!(
            Err(FormValidationError::UnknownKey("zzz".into())),
            FormValues::from_iter([("a", "x"), ("zzz", "y")]).validate(&widgets)
        );
        assert!(matches!(
            FormValues::from_iter([("a", 42)]).validate(&widgets),
            Err(FormValidationError::WrongType { .. })
        ));
    }

    #[test]
    fn test_to_rhai_map_fills_defaults() {
        let widgets = [
            text_input("a", true, None),
            text_input("b", false, Some("fallback")),
            text_input("c", false, None),
        ];
        let map = FormValues::from_iter([("a", "x")])
            .to_rhai_map(&widgets)
            .unwrap();

        assert_eq!("x", map["a"].clone().into_string().unwrap());
        assert_eq!("fallback", map["b"].clone().into_string().unwrap());
        assert_eq!("", map["c"].clone().into_string().unwrap());
    }

    #[test]
    fn test_list_from_dynamic_rejects_duplicates_and_non_widgets() {
        let widget = |key: &str| {
            let FormWidget::TextInput(input) = text_input(key, true, None) else {
                unreachable!()
            };
            rhai::Dynamic::from(input)
        };

        let ok: rhai::Array = vec![widget("a"), widget("b")];
        assert_eq!(
            2,
            FormWidget::list_from_dynamic(ok.into(), "form")
                .unwrap()
                .len()
        );

        let duplicate: rhai::Array = vec![widget("a"), widget("a")];
        assert!(FormWidget::list_from_dynamic(duplicate.into(), "form").is_err());

        let not_a_widget: rhai::Array = vec![widget("a"), "nope".into()];
        assert!(FormWidget::list_from_dynamic(not_a_widget.into(), "form").is_err());
    }
}
