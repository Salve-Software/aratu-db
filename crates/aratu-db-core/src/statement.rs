/// SQL with its parameters, in the order of their `?`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement<P> {
    pub sql: String,
    pub params: Vec<P>,
}
