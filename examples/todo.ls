// Todo App - 列表 + 条件渲染 + 数据类示例

data class TodoItem(text: String, done: Bool = false)

@App(package = "com.example.todo", version = "1.0.0")
class TodoApp extends LumiApp {
    @State var items: List<TodoItem> = []
    @State var input: String = ""

    fun addItem() {
        if !input.isEmpty() {
            items.add(TodoItem(text: input))
            input = ""
        }
    }

    override fun body(): View {
        Column(spacing: 12) {
            Text("Todo List (${items.size})").style(.headline)

            Row(spacing: 8) {
                Input("New task...", bind: input).flex(1.0)
                Button("Add") { addItem() }
            }

            ScrollView {
                for (i, item) in items.enumerated() {
                    Row(spacing: 8, padding: [8, 12]) {
                        Toggle(bind: items[i].done)
                        Text(item.text)
                            .opacity(item.done ? 0.4 : 1.0)
                            .flex(1.0)
                        Button("X") { items.removeAt(i) }
                    }
                    Divider()
                }

                if items.isEmpty {
                    Text("No tasks yet!").color(0.5, 0.5, 0.5).align(.center)
                }
            }
        }
    }
}
