use crate::Field;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputLayout {
    pub order: Option<usize>,
    pub right: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub start_row: bool,
    pub width: Option<u16>,
    pub height: Option<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FormColumn {
    Auto,
    Left,
    Right,
}

impl InputLayout {
    pub fn column(&self) -> FormColumn {
        if self.right {
            FormColumn::Right
        } else if self.start_row {
            FormColumn::Left
        } else {
            FormColumn::Auto
        }
    }

    pub fn set_column(&mut self, column: FormColumn) {
        self.right = column == FormColumn::Right;
        self.start_row = column == FormColumn::Left;
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FieldLayout {
    pub query: InputLayout,
    pub edit: InputLayout,
    pub column_order: Option<usize>,
    pub column_width: Option<u16>,
}
impl FieldLayout {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    Query,
    Edit,
}

impl Form {
    pub fn layout(self, field: &Field) -> &InputLayout {
        match self {
            Self::Query => &field.layout.query,
            Self::Edit => &field.layout.edit,
        }
    }
    pub fn layout_mut(self, field: &mut Field) -> &mut InputLayout {
        match self {
            Self::Query => &mut field.layout.query,
            Self::Edit => &mut field.layout.edit,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Region {
    Inputs(Form),
    Columns,
}
impl Region {
    pub fn fields(self, fields: &[Field]) -> Vec<&Field> {
        self.indices(fields)
            .into_iter()
            .map(|i| &fields[i])
            .collect()
    }

    pub fn indices(self, fields: &[Field]) -> Vec<usize> {
        let mut indices: Vec<_> = (0..fields.len())
            .filter(|&i| match self {
                Self::Inputs(Form::Query) => !fields[i].query.is_empty(),
                Self::Inputs(Form::Edit) => fields[i].edit,
                Self::Columns => fields[i].column,
            })
            .collect();
        indices.sort_by_key(|&i| {
            let order = match self {
                Self::Inputs(form) => form.layout(&fields[i]).order,
                Self::Columns => fields[i].layout.column_order,
            };
            // Newly added fields follow fields that have been explicitly arranged.
            (order.is_none(), order.unwrap_or(i))
        });
        indices
    }

    pub fn move_field(self, fields: &mut [Field], index: usize, offset: isize) {
        let visible = self.indices(fields);
        self.move_visible(fields, &visible, index, offset);
    }

    pub fn move_visible(
        self,
        fields: &mut [Field],
        visible: &[usize],
        index: usize,
        offset: isize,
    ) {
        let Some(pos) = visible.iter().position(|&i| i == index) else {
            return;
        };
        let Some(neighbor) = pos
            .checked_add_signed(offset)
            .and_then(|pos| visible.get(pos))
        else {
            return;
        };
        let mut indices = self.indices(fields);
        let (Some(from), Some(to)) = (
            indices.iter().position(|&i| i == index),
            indices.iter().position(|i| i == neighbor),
        ) else {
            return;
        };
        indices.swap(from, to);
        for (position, i) in indices.into_iter().enumerate() {
            match self {
                Self::Inputs(form) => form.layout_mut(&mut fields[i]).order = Some(position),
                Self::Columns => fields[i].layout.column_order = Some(position),
            }
        }
    }
}
pub const MIN_WIDTH: u16 = 66;
pub const MAX_WIDTH: u16 = 1600;
pub const MIN_HEIGHT: u16 = 24;
pub const MAX_HEIGHT: u16 = 240;

impl FieldLayout {
    pub fn validate(&self) -> bool {
        let width = |w: Option<u16>| w.is_none_or(|v| (MIN_WIDTH..=MAX_WIDTH).contains(&v));
        width(self.column_width)
            && [self.query, self.edit].iter().all(|p| {
                width(p.width)
                    && p.height
                        .is_none_or(|h| (MIN_HEIGHT..=MAX_HEIGHT).contains(&h))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placements_survive_publish_and_new_fields_follow_manual_order() {
        let field = Field {
            key: "name".into(),
            label: "姓名".into(),
            query: "q".into(),
            edit: true,
            column: true,
            ..Default::default()
        };
        let old = serde_json::to_value(&field).unwrap();
        assert!(old.get("layout").is_none());
        let mut fields = vec![serde_json::from_value(old).unwrap(), field.clone()];
        Region::Columns.move_field(&mut fields, 1, -1);
        fields[1].layout.column_width = Some(310);
        fields[1].layout.query.right = true;
        fields.push(field);
        let value = serde_json::to_string(&fields).unwrap();
        let fields: Vec<Field> = serde_json::from_str(&value).unwrap();
        assert_eq!(Region::Columns.indices(&fields), [1, 0, 2]);
        assert_eq!(Region::Inputs(Form::Edit).indices(&fields), [0, 1, 2]);
        assert_eq!(fields[1].layout.column_width, Some(310));
        assert!(fields[1].layout.query.right);
        assert_eq!(fields[1].layout.edit, InputLayout::default());
    }
}
