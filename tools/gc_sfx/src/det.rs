//! The same sums on every machine: sines, exponentials and powers from the
//! pure-Rust `libm`, not the system's maths library, whose last bits differ
//! from one C library version to the next (CI's newer Linux rebuilt a
//! different bank from the same recipes).

pub trait Det {
    fn dsin(self) -> Self;
    fn dcos(self) -> Self;
    fn dtanh(self) -> Self;
    fn dexp(self) -> Self;
    fn dpowf(self, e: Self) -> Self;
}

impl Det for f32 {
    fn dsin(self) -> f32 {
        libm::sinf(self)
    }
    fn dcos(self) -> f32 {
        libm::cosf(self)
    }
    fn dtanh(self) -> f32 {
        libm::tanhf(self)
    }
    fn dexp(self) -> f32 {
        libm::expf(self)
    }
    fn dpowf(self, e: f32) -> f32 {
        libm::powf(self, e)
    }
}
