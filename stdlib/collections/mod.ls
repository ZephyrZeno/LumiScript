// lumi.collections - Collection methods currently backed by the LumiScript VM

extension List {
    fun length(): Int {}
    fun get(index: Int): Any? {}
    fun contains(value: Any): Bool {}
    fun drop(n: Int): List<Any> {}
    fun dropLast(n: Int): List<Any> {}
    fun join(separator: String = ", "): String {}
    fun first(): Any? {}
    fun last(): Any? {}
    fun isEmpty(): Bool {}
    fun isNotEmpty(): Bool { return !isEmpty() }
}

extension Map {
    fun length(): Int {}
    fun containsKey(key: Any): Bool {}
    fun get(key: Any): Any {}
}

extension String {
    fun length(): Int {}
    fun split(delimiter: String): List<String> {}
    fun trim(): String {}
    fun startsWith(prefix: String): Bool {}
    fun endsWith(suffix: String): Bool {}
    fun contains(sub: String): Bool {}
    fun replace(old: String, new: String): String {}
    fun toUpperCase(): String {}
    fun toLowerCase(): String {}
    fun substring(start: Int, end: Int? = null): String {}
    fun reversed(): String {}
    fun isEmpty(): Bool {}
    fun isNotEmpty(): Bool { return !isEmpty() }
}
