// Counter App - @State 响应式示例

@App(package = "com.example.counter", version = "1.0.0")
class CounterApp extends LumiApp {
    @State var count: Int = 0

    override fun body(): View {
        Column(spacing: 16, padding: 24) {
            Text("Count: ${count}").style(.headline)
            Row(spacing: 12) {
                Button("-") { count -= 1 }
                Button("+") { count += 1 }
                Button("Reset") { count = 0 }
            }
        }
    }
}
