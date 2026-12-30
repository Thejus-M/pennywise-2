//! Pure money rules for Pennywise 2.0.
//!
//! No IO lives here: inputs and outputs are plain structs, so the same code runs
//! in the server and, through `pennywise-core-wasm`, in the PWA. Nothing here reads
//! a clock or makes an id, so every function is deterministic.
//! See `docs/ARCHITECTURE.md` and `docs/DATA-MODEL.md`.

/// A closed set of names stored as text (`flow`, `kind`, ...): `as_str`, `FromStr`,
/// serde, `ALL`, and `sql_list` for the matching SQL `CHECK`.
macro_rules! str_enum {
    ($(#[$m:meta])* pub enum $name:ident { $($(#[$vm:meta])* $v:ident = $s:literal,)* }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord,
                 serde::Serialize, serde::Deserialize)]
        pub enum $name {
            $($(#[$vm])* #[serde(rename = $s)] $v,)*
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v,)*];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$v => $s,)*
                }
            }

            /// `'a', 'b', ...`: the list a SQL `CHECK (x IN (...))` must use.
            pub fn sql_list() -> String {
                Self::ALL
                    .iter()
                    .map(|v| format!("'{}'", v.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::UnknownName;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($s => Ok($name::$v),)*
                    _ => Err(crate::UnknownName {
                        kind: stringify!($name),
                        name: s.chars().take(40).collect(),
                    }),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

pub mod account;
pub mod balance;
pub mod bill;
pub mod bill_join;
pub mod bill_kind;
pub mod calendar;
pub mod card;
pub mod category;
pub mod delivery;
pub mod display;
pub mod flow;
pub mod fuel;
pub mod goods;
pub mod itemize;
pub mod matcher;
pub mod money;
pub mod payee;
pub mod rail;
pub mod recurring;
pub mod refund;
pub mod remind;
pub mod rule;
pub mod transfer;
pub mod trip;

/// A name that is not in a closed set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownName {
    pub kind: &'static str,
    pub name: String,
}

impl std::fmt::Display for UnknownName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown {}: {}", self.kind, self.name)
    }
}

impl std::error::Error for UnknownName {}
