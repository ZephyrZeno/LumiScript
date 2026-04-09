// lumi.app - LumiScript application framework contracts

class AppContext {
    fun packageName(): String { /* runtime */ }
    fun version(): String { /* runtime */ }
}

class Navigator {
    fun push(route: String): Void { /* runtime */ }
    fun pop(): Void { /* runtime */ }
    fun replace(route: String): Void { /* runtime */ }
}

class Lifecycle {
    fun onCreate(): Void {}
    fun onResume(): Void {}
    fun onPause(): Void {}
    fun onDestroy(): Void {}
}
