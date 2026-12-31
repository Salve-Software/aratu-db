use serde::de::DeserializeOwned;

use crate::{Column, Field};

/// Some columns of the table `T`, as a tuple: `(Task::id, Task::title)`.
#[diagnostic::on_unimplemented(
    message = "expected a tuple of columns of `{T}`",
    note = "a single column needs a comma: `(Task::title,)`",
    note = "a tuple has up to twelve columns. For more of them, use a struct with `#[derive(Row)]`"
)]
pub trait Columns<T> {
    /// The tuple that each row is read into.
    type Row: DeserializeOwned + Send + 'static;

    #[doc(hidden)]
    fn names(&self) -> String;
}

macro_rules! tuples_of_columns {
    ($(($($name:ident)+))+) => {
        $(impl<T, $($name: Field),+> Columns<T> for ($(Column<T, $name>,)+) {
            type Row = ($($name,)+);

            #[expect(non_snake_case, reason = "each variable has the name of its type")]
            fn names(&self) -> String {
                let ($($name,)+) = self;
                format!("\"{}\"", [$($name.name),+].join("\", \""))
            }
        })+
    };
}

tuples_of_columns! {
    (A)
    (A B)
    (A B C)
    (A B C D)
    (A B C D E)
    (A B C D E F)
    (A B C D E F G)
    (A B C D E F G H)
    (A B C D E F G H I)
    (A B C D E F G H I J)
    (A B C D E F G H I J K)
    (A B C D E F G H I J K L)
}
