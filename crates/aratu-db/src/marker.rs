//! Tells the implementations of `IntoOperand`, `IntoList` and `IntoValue` apart. The compiler infers them.

#[derive(Debug)]
pub struct ByValue;
#[derive(Debug)]
pub struct ByReference;
#[derive(Debug)]
pub struct ByInnerValue;
#[derive(Debug)]
pub struct BySignal;
#[derive(Debug)]
pub struct ByMemo;
#[derive(Debug)]
pub struct ByClosure;
