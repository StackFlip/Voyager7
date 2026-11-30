//! Caller-facing text attributes and font metadata identifiers.
use alloc::{string::String, vec::Vec};

/// Minimal font identity and style types, source-compatible with the subset of
/// `fontdb` that `v7-text` callers use.
pub mod fontdb {
    /// Opaque handle to a loaded face in an [`Engine`](crate::Engine).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct ID(pub(crate) u32);

    /// OpenType `usWeightClass` (400 regular, 700 bold).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Weight(pub u16);

    impl Weight {
        pub const THIN: Self = Self(100);
        pub const EXTRA_LIGHT: Self = Self(200);
        pub const LIGHT: Self = Self(300);
        pub const NORMAL: Self = Self(400);
        pub const MEDIUM: Self = Self(500);
        pub const SEMIBOLD: Self = Self(600);
        pub const BOLD: Self = Self(700);
        pub const EXTRA_BOLD: Self = Self(800);
        pub const BLACK: Self = Self(900);
    }

    impl Default for Weight {
        fn default() -> Self {
            Self::NORMAL
        }
    }

    /// Face slant.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Style {
        #[default]
        Normal,
        Italic,
        Oblique,
    }

    /// OpenType `usWidthClass` (1..=9, 5 normal).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Stretch {
        UltraCondensed,
        ExtraCondensed,
        Condensed,
        SemiCondensed,
        #[default]
        Normal,
        SemiExpanded,
        Expanded,
        ExtraExpanded,
        UltraExpanded,
    }

    impl Stretch {
        #[must_use]
        pub const fn to_number(self) -> u16 {
            match self {
                Self::UltraCondensed => 1,
                Self::ExtraCondensed => 2,
                Self::Condensed => 3,
                Self::SemiCondensed => 4,
                Self::Normal => 5,
                Self::SemiExpanded => 6,
                Self::Expanded => 7,
                Self::ExtraExpanded => 8,
                Self::UltraExpanded => 9,
            }
        }

        #[must_use]
        pub const fn from_os2(value: u16) -> Self {
            match value {
                1 => Self::UltraCondensed,
                2 => Self::ExtraCondensed,
                3 => Self::Condensed,
                4 => Self::SemiCondensed,
                6 => Self::SemiExpanded,
                7 => Self::Expanded,
                8 => Self::ExtraExpanded,
                9 => Self::UltraExpanded,
                _ => Self::Normal,
            }
        }
    }
}

/// Requested font family.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Family<'a> {
    Name(&'a str),
    Serif,
    #[default]
    SansSerif,
    Cursive,
    Fantasy,
    Monospace,
}

/// Four-byte OpenType feature tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FeatureTag([u8; 4]);

impl FeatureTag {
    #[must_use]
    pub const fn new(tag: &[u8; 4]) -> Self {
        Self(*tag)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 4] {
        &self.0
    }
}

/// One OpenType feature setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Feature {
    pub tag: FeatureTag,
    pub value: u32,
}

/// Caller-configured OpenType feature overrides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontFeatures {
    pub features: Vec<Feature>,
}

impl FontFeatures {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            features: Vec::new(),
        }
    }

    pub fn set(&mut self, tag: FeatureTag, value: u32) -> &mut Self {
        if let Some(existing) = self.features.iter_mut().find(|f| f.tag == tag) {
            existing.value = value;
        } else {
            self.features.push(Feature { tag, value });
        }
        self
    }
}

/// Text shaping attributes for a single line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attrs<'a> {
    pub family: Family<'a>,
    pub weight: fontdb::Weight,
    pub style: fontdb::Style,
    pub stretch: fontdb::Stretch,
    pub font_features: FontFeatures,
}

impl<'a> Attrs<'a> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            family: Family::SansSerif,
            weight: fontdb::Weight::NORMAL,
            style: fontdb::Style::Normal,
            stretch: fontdb::Stretch::Normal,
            font_features: FontFeatures::new(),
        }
    }

    #[must_use]
    pub const fn family(mut self, family: Family<'a>) -> Self {
        self.family = family;
        self
    }

    #[must_use]
    pub const fn weight(mut self, weight: fontdb::Weight) -> Self {
        self.weight = weight;
        self
    }

    #[must_use]
    pub const fn style(mut self, style: fontdb::Style) -> Self {
        self.style = style;
        self
    }

    #[must_use]
    pub const fn stretch(mut self, stretch: fontdb::Stretch) -> Self {
        self.stretch = stretch;
        self
    }

    #[must_use]
    pub fn font_features(mut self, font_features: FontFeatures) -> Self {
        self.font_features = font_features;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FamilyOwned {
    Name(String),
    Serif,
    SansSerif,
    Cursive,
    Fantasy,
    Monospace,
}

impl FamilyOwned {
    fn from_family(family: Family<'_>) -> Self {
        match family {
            Family::Name(n) => Self::Name(n.into()),
            Family::Serif => Self::Serif,
            Family::SansSerif => Self::SansSerif,
            Family::Cursive => Self::Cursive,
            Family::Fantasy => Self::Fantasy,
            Family::Monospace => Self::Monospace,
        }
    }

    fn as_family(&self) -> Family<'_> {
        match self {
            Self::Name(n) => Family::Name(n.as_str()),
            Self::Serif => Family::Serif,
            Self::SansSerif => Family::SansSerif,
            Self::Cursive => Family::Cursive,
            Self::Fantasy => Family::Fantasy,
            Self::Monospace => Family::Monospace,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AttrsOwned {
    family: FamilyOwned,
    weight: fontdb::Weight,
    style: fontdb::Style,
    stretch: fontdb::Stretch,
    font_features: FontFeatures,
}

impl AttrsOwned {
    pub(crate) fn new(attrs: &Attrs<'_>) -> Self {
        Self {
            family: FamilyOwned::from_family(attrs.family),
            weight: attrs.weight,
            style: attrs.style,
            stretch: attrs.stretch,
            font_features: attrs.font_features.clone(),
        }
    }

    pub(crate) fn matches(&self, attrs: &Attrs<'_>) -> bool {
        self.family.as_family() == attrs.family
            && self.weight == attrs.weight
            && self.style == attrs.style
            && self.stretch == attrs.stretch
            && self.font_features == attrs.font_features
    }
}
