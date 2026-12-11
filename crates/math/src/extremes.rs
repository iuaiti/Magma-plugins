pub trait JavaFloat: Copy {
    fn java_min(self, other: Self) -> Self;
    fn java_max(self, other: Self) -> Self;
    fn java_clamp(self, min: Self, max: Self) -> Self;
    fn java_equals(self, other: Self) -> bool;
}

macro_rules! java_float {
    ($($float:ty),*) => {$(
        impl JavaFloat for $float {
            #[inline]
            fn java_min(self, other: $float) -> $float {
                if self.is_nan() {
                    return self;
                }
                if self == 0.0 && other == 0.0 && other.is_sign_negative() {
                    return other;
                }
                if self <= other { self } else { other }
            }

            #[inline]
            fn java_max(self, other: $float) -> $float {
                if self.is_nan() {
                    return self;
                }
                if self == 0.0 && other == 0.0 && self.is_sign_negative() {
                    return other;
                }
                if self >= other { self } else { other }
            }

            #[inline]
            fn java_clamp(self, min: $float, max: $float) -> $float {
                assert!(!min.is_nan() && !max.is_nan() && min.total_cmp(&max).is_le(), "{min} > {max}");
                max.java_min(self.java_max(min))
            }

            #[inline]
            fn java_equals(self, other: $float) -> bool {
                if self.is_nan() || other.is_nan() {
                    return self.is_nan() && other.is_nan();
                }
                self.to_bits() == other.to_bits()
            }
        }
    )*};
}

java_float!(f32, f64);

#[inline]
pub fn java_min<T: JavaFloat>(a: T, b: T) -> T {
    a.java_min(b)
}

#[inline]
pub fn java_max<T: JavaFloat>(a: T, b: T) -> T {
    a.java_max(b)
}

#[inline]
pub fn java_clamp<T: JavaFloat>(value: T, min: T, max: T) -> T {
    value.java_clamp(min, max)
}
