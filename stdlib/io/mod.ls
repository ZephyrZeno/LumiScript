// lumi.io — File & IO Operations

class File {
    fun read(path: String): String {
        // Read entire file as string
    }

    fun readBytes(path: String): List<Int> {
        // Read file as byte array
    }

    fun write(path: String, content: String): Void {
        // Write string to file
    }

    fun append(path: String, content: String): Void {
        // Append string to file
    }

    fun exists(path: String): Bool {
        // Check if file exists
    }

    fun delete(path: String): Bool {
        // Delete file
    }

    fun size(path: String): Int {
        // Get file size in bytes
    }
}

class Directory {
    fun list(path: String): List<String> {
        // List directory contents
    }

    fun create(path: String): Bool {
        // Create directory (and parents)
    }

    fun exists(path: String): Bool {
        // Check if directory exists
    }

    fun delete(path: String, recursive: Bool = false): Bool {
        // Delete directory
    }
}

class Path {
    fun join(parts: List<String>): String {
        // Join path components
    }

    fun parent(path: String): String {
        // Get parent directory
    }

    fun filename(path: String): String {
        // Get filename from path
    }

    fun extension(path: String): String? {
        // Get file extension
    }
}

fun print(value: Any): Void {
    // Print to stdout
}

fun println(value: Any): Void {
    // Print to stdout with newline
}

fun readLine(): String {
    // Read a line from stdin
}
