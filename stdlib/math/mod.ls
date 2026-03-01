// lumi.math — Math Functions Library

class Math {
    let PI: Float = 3.141592653589793
    let E: Float = 2.718281828459045
    let TAU: Float = 6.283185307179586

    fun abs(x: Float): Float { if x < 0.0 { return -x } else { return x } }
    fun abs(x: Int): Int { if x < 0 { return -x } else { return x } }

    fun min(a: Float, b: Float): Float { if a < b { return a } else { return b } }
    fun max(a: Float, b: Float): Float { if a > b { return a } else { return b } }
    fun clamp(value: Float, lo: Float, hi: Float): Float { return max(lo, min(hi, value)) }

    fun floor(x: Float): Int { /* native */ }
    fun ceil(x: Float): Int { /* native */ }
    fun round(x: Float): Int { /* native */ }

    fun sqrt(x: Float): Float { /* native */ }
    fun pow(base: Float, exp: Float): Float { /* native */ }
    fun log(x: Float): Float { /* native */ }
    fun log2(x: Float): Float { /* native */ }
    fun log10(x: Float): Float { /* native */ }

    fun sin(x: Float): Float { /* native */ }
    fun cos(x: Float): Float { /* native */ }
    fun tan(x: Float): Float { /* native */ }
    fun asin(x: Float): Float { /* native */ }
    fun acos(x: Float): Float { /* native */ }
    fun atan(x: Float): Float { /* native */ }
    fun atan2(y: Float, x: Float): Float { /* native */ }
}

class Random {
    fun nextInt(bound: Int = 2147483647): Int { /* native */ }
    fun nextFloat(): Float { /* native */ }
    fun nextBool(): Bool { return nextFloat() < 0.5 }
    fun range(min: Int, max: Int): Int { return min + nextInt(max - min) }
}
