// lumi.system - LumiOS system services and event bridge

class System {
    fun defaultSocketPath(): String { /* native */ }

    fun publishEvent(
        channel: String,
        eventType: String,
        source: String,
        payload: String,
        socketPath: String? = null
    ): Bool { /* native */ }

    fun publishStateUpdated(source: String, payload: String): Bool {
        return publishEvent("system", "system.state.updated", source, payload)
    }

    fun publishStateRejected(source: String, payload: String): Bool {
        return publishEvent("system", "system.state.rejected", source, payload)
    }
}

class Log {
    fun debug(message: String): Void { /* native */ }
    fun info(message: String): Void { /* native */ }
    fun warn(message: String): Void { /* native */ }
    fun error(message: String): Void { /* native */ }
}
