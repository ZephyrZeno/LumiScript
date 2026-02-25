// Hello World - LumiScript 最简示例

@App(package = "com.example.hello", version = "1.0.0")
class HelloApp extends LumiApp {
    override fun body(): View {
        Column(spacing: 16) {
            Text("Hello, LumiOS!").style(.headline)
            Text("Built with LumiScript").style(.caption)
        }
    }
}
