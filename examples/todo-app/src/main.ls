// Todo App — LumiScript 示例应用
// 展示列表渲染、状态管理、用户输入、条件渲染

import lumi.app
import lumi.ui
import lumi.collections

data class TodoItem(id: Int, text: String, done: Bool)

@App(package = "com.example.todo", version = "1.0.0")
class TodoApp {
    @State var todos: List<TodoItem> = []
    @State var input: String = ""
    @State var nextId: Int = 1
    @State var filter: String = "all"  // "all", "active", "done"

    @Computed var filteredTodos: List<TodoItem> {
        return when filter {
            "active" -> todos.filter { !it.done }
            "done" -> todos.filter { it.done }
            else -> todos
        }
    }

    @Computed var activeCount: Int {
        return todos.filter { !it.done }.length
    }

    fun addTodo() {
        if input.trim().isNotEmpty() {
            todos = todos + [TodoItem(nextId, input.trim(), false)]
            nextId += 1
            input = ""
        }
    }

    fun toggleTodo(id: Int) {
        todos = todos.map { item ->
            if item.id == id {
                TodoItem(item.id, item.text, !item.done)
            } else {
                item
            }
        }
    }

    fun deleteTodo(id: Int) {
        todos = todos.filter { it.id != id }
    }

    fun clearDone() {
        todos = todos.filter { !it.done }
    }

    view {
        Column(spacing: 16) {
            // Header
            Text("Todo List")
                .fontSize(28)
                .fontWeight(FontWeight.bold)
                .color(Color.primary)

            // Input row
            Row(spacing: 8) {
                TextField(placeholder: "What needs to be done?")
                    .text(input)
                    .onChanged { input = it }
                    .onSubmit { addTodo() }
                    .style(flex: 1)

                Button("Add") { addTodo() }
                    .style(width: 64, height: 40)
            }

            // Filter tabs
            Row(spacing: 8) {
                Button("All") { filter = "all" }
                    .style(background: if filter == "all" { Color.primary } else { Color.gray })

                Button("Active") { filter = "active" }
                    .style(background: if filter == "active" { Color.primary } else { Color.gray })

                Button("Done") { filter = "done" }
                    .style(background: if filter == "done" { Color.primary } else { Color.gray })
            }

            // Todo list
            if filteredTodos.isEmpty() {
                Text(if filter == "all" { "No todos yet. Add one above!" } else { "No ${filter} todos" })
                    .fontSize(14)
                    .color(Color.gray)
                    .padding(20)
            } else {
                List(items: filteredTodos) { item ->
                    TodoItemView(item: item, onToggle: { toggleTodo(item.id) }, onDelete: { deleteTodo(item.id) })
                }
            }

            // Footer
            Row(spacing: 12) {
                Text("${activeCount} items left")
                    .fontSize(12)
                    .color(Color.gray)

                if todos.any { it.done } {
                    Button("Clear done") { clearDone() }
                        .style(fontSize: 12)
                }
            }
        }
        .padding(20)
    }
}

// Reusable component for a single todo item
component TodoItemView(item: TodoItem, onToggle: () -> Void, onDelete: () -> Void) {
    Card(elevation: 1.0) {
        Row(spacing: 12) {
            Switch(checked: item.done, onToggle: { _ -> onToggle() })

            Text(item.text)
                .fontSize(16)
                .color(if item.done { Color.gray } else { Color.primary })
                .style(textDecoration: if item.done { "line-through" } else { "none" })
                .style(flex: 1)

            Button("x") { onDelete() }
                .style(width: 32, height: 32, background: Color(220, 50, 50))
        }
        .padding(12)
    }
}
