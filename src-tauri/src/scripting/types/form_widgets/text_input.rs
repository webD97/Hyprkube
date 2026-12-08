use serde::Serialize;

use super::WidgetBase;

/// A single-line text input.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextInput {
    #[serde(flatten)]
    pub base: WidgetBase,
}

impl rhai::CustomType for TextInput {
    fn build(mut builder: rhai::TypeBuilder<Self>) {
        builder
            .with_name("TextInput")
            .with_fn("TextInput", <rhai::Map as TryInto<Self>>::try_into);
    }
}

impl TryFrom<rhai::Map> for TextInput {
    type Error = Box<rhai::EvalAltResult>;

    fn try_from(mut value: rhai::Map) -> Result<Self, Self::Error> {
        Ok(Self {
            base: WidgetBase::take_from(&mut value, "TextInput")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn test_all_keys_given() {
        let map = rhai::Map::from_iter([
            ("key".into(), "region".into()),
            ("label".into(), "Region".into()),
            ("placeholder".into(), "eu-west-1".into()),
            ("default".into(), "eu-central-1".into()),
            ("required".into(), false.into()),
        ]);

        let input: TextInput = map.try_into().unwrap();

        assert_eq!("region", input.base.key);
        assert_eq!("Region", input.base.label);
        assert_eq!(Some("eu-west-1"), input.base.placeholder.as_deref());
        assert_eq!(Some("eu-central-1"), input.base.default.as_deref());
        assert!(!input.base.required);
    }

    #[test]
    pub fn test_optional_keys_defaults() {
        let map = rhai::Map::from_iter([
            ("key".into(), "region".into()),
            ("label".into(), "Region".into()),
        ]);

        let input: TextInput = map.try_into().unwrap();

        assert!(input.base.placeholder.is_none());
        assert!(input.base.default.is_none());
        assert!(input.base.required);
    }

    #[test]
    pub fn test_err_on_missing_required_keys() {
        let without_label = rhai::Map::from_iter([("key".into(), "region".into())]);
        let without_key = rhai::Map::from_iter([("label".into(), "Region".into())]);
        let empty_key =
            rhai::Map::from_iter([("key".into(), "".into()), ("label".into(), "Region".into())]);

        assert!(TryInto::<TextInput>::try_into(without_label).is_err());
        assert!(TryInto::<TextInput>::try_into(without_key).is_err());
        assert!(TryInto::<TextInput>::try_into(empty_key).is_err());
    }

    #[test]
    pub fn test_err_on_wrong_types() {
        let map = rhai::Map::from_iter([
            ("key".into(), "region".into()),
            ("label".into(), "Region".into()),
            ("required".into(), "yes".into()),
        ]);

        assert!(TryInto::<TextInput>::try_into(map).is_err());
    }
}
