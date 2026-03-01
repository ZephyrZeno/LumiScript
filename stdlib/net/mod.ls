// lumi.net — Networking Library

class Http {
    async fun get(url: String): HttpResponse {
        // HTTP GET request
    }

    async fun post(url: String, body: String, contentType: String = "application/json"): HttpResponse {
        // HTTP POST request
    }

    async fun put(url: String, body: String): HttpResponse {
        // HTTP PUT request
    }

    async fun delete(url: String): HttpResponse {
        // HTTP DELETE request
    }
}

data class HttpResponse(
    statusCode: Int,
    body: String,
    headers: Map<String, String>
)

class Json {
    fun parse(text: String): Any {
        // Parse JSON string into object
    }

    fun stringify(value: Any, pretty: Bool = false): String {
        // Convert object to JSON string
    }
}

class WebSocket {
    async fun connect(url: String): WebSocketConnection {
        // Create WebSocket connection
    }
}

class WebSocketConnection {
    async fun send(message: String): Void {}
    async fun receive(): String {}
    fun close(): Void {}
    var onMessage: ((String) -> Void)? = null
    var onClose: (() -> Void)? = null
}
