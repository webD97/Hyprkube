use serde::Serialize;

/// Fields shared by all form widgets.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WidgetBase {
    /// Key under which the widget's value is stored in `FormValues`
    pub key: String,
    /// Human-readable label shown next to the widget
    pub label: String,
    /// Hint shown inside the empty widget
    pub placeholder: Option<String>,
    /// Value the widget is pre-filled with. Also used when an optional value is absent.
    pub default: Option<String>,
    /// Whether a non-empty value must be provided. Defaults to `true`.
    pub required: bool,
}

impl WidgetBase {
    /// Takes the common widget keys out of `map`, leaving widget-specific keys behind.
    pub(super) fn take_from(
        map: &mut rhai::Map,
        widget: &str,
    ) -> Result<Self, Box<rhai::EvalAltResult>> {
        let key = take_required_string(map, widget, "key")?;

        if key.is_empty() {
            return Err(format!("{widget}: `key` must not be empty").into());
        }

        Ok(Self {
            key,
            label: take_required_string(map, widget, "label")?,
            placeholder: take_optional_string(map, widget, "placeholder")?,
            default: take_optional_string(map, widget, "default")?,
            required: map
                .remove("required")
                .map(|v| {
                    v.as_bool()
                        .map_err(|_| format!("{widget}: `required` must be a bool"))
                })
                .transpose()?
                .unwrap_or(true),
        })
    }
}

pub(super) fn take_required_string(
    map: &mut rhai::Map,
    widget: &str,
    field: &str,
) -> Result<String, Box<rhai::EvalAltResult>> {
    map.remove(field)
        .ok_or_else(|| format!("{widget}: missing `{field}`"))?
        .into_string()
        .map_err(|_| format!("{widget}: `{field}` must be a string").into())
}

pub(super) fn take_optional_string(
    map: &mut rhai::Map,
    widget: &str,
    field: &str,
) -> Result<Option<String>, Box<rhai::EvalAltResult>> {
    map.remove(field)
        .filter(|v| !v.is_unit())
        .map(|v| {
            v.into_string()
                .map_err(|_| format!("{widget}: `{field}` must be a string").into())
        })
        .transpose()
}
