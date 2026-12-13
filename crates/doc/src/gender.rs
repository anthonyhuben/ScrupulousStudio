//! User-assigned character categories and presentation-neutral analysis results.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gender {
    Men,
    Women,
    #[default]
    Unspecified,
}
impl Gender {
    pub const ALL: [Self; 3] = [Self::Men, Self::Women, Self::Unspecified];
    pub fn label(self) -> &'static str {
        match self {
            Self::Men => "Men",
            Self::Women => "Women",
            Self::Unspecified => "Unspecified",
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Men => 0,
            Self::Women => 1,
            Self::Unspecified => 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GenderTotals {
    pub characters: usize,
    pub lines: usize,
    pub words: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenderCharacter {
    pub name: String,
    pub gender: Gender,
    pub lines: usize,
    pub words: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GenderAnalysis {
    pub characters: Vec<GenderCharacter>,
    pub totals: [GenderTotals; 3],
    pub scenes_with_women: usize,
    pub scenes: usize,
}
impl GenderAnalysis {
    /// Largest remainders keep displayed whole percentages summing to 100.
    pub fn percentages(values: [usize; 3]) -> [usize; 3] {
        let total: usize = values.iter().sum();
        if total == 0 {
            return [0; 3];
        }
        let mut result = values.map(|n| n * 100 / total);
        let mut order = [0, 1, 2];
        order.sort_by_key(|i| std::cmp::Reverse(values[*i] * 100 % total));
        for i in order.into_iter().take(100 - result.iter().sum::<usize>()) {
            result[i] += 1;
        }
        result
    }
}
