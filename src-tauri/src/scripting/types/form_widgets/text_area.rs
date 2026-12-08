use serde::Serialize;

use super::WidgetBase;

const DEFAULT_ROWS: i64 = 8;

/// A multi-line text input.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextArea {
    #[serde(flatten)]
    pub base: WidgetBase,
    /// Visible height in lines of text
    pub rows: i64,
}

impl rhai::CustomType for TextArea {
    fn build(mut builder: rhai::TypeBuilder<Self>) {
        builder
            .with_name("TextArea")
            .with_fn("TextArea", <rhai::Map as TryInto<Self>>::try_into);
    }
}

impl TryFrom<rhai::Map> for TextArea {
    type Error = Box<rhai::EvalAltResult>;

    fn try_from(mut value: rhai::Map) -> Result<Self, Self::Error> {
        let base = WidgetBase::take_from(&mut value, "TextArea")?;

        let rows = value
            .remove("rows")
            .map(|v| {
                v.as_int()
                    .ok()
                    .filter(|rows| *rows > 0)
                    .ok_or("TextArea: `rows` must be a positive integer")
            })
            .transpose()?
            .unwrap_or(DEFAULT_ROWS);

        Ok(Self { base, rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn test_all_keys_given() {
        let map = rhai::Map::from_iter([
            ("key".into(), "kubeconfig".into()),
            ("label".into(), "Kubeconfig".into()),
            ("rows".into(), (16 as rhai::INT).into()),
        ]);

        let area: TextArea = map.try_into().unwrap();

        assert_eq!("kubeconfig", area.base.key);
        assert_eq!(16, area.rows);
    }

    #[test]
    pub fn test_optional_keys_defaults() {
        let map = rhai::Map::from_iter([
            ("key".into(), "kubeconfig".into()),
            ("label".into(), "Kubeconfig".into()),
        ]);

        let area: TextArea = map.try_into().unwrap();

        assert_eq!(DEFAULT_ROWS, area.rows);
        assert!(area.base.required);
    }

    #[test]
    pub fn test_err_on_invalid_rows() {
        let map = rhai::Map::from_iter([
            ("key".into(), "kubeconfig".into()),
            ("label".into(), "Kubeconfig".into()),
            ("rows".into(), (0 as rhai::INT).into()),
        ]);

        assert!(TryInto::<TextArea>::try_into(map).is_err());
    }
}
