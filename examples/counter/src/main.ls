// Counter App — LumiScript 示例应用
// 展示声明式 UI、状态管理、事件处理

import lumi.app
import lumi.ui

@App(package = "com.example.counter", version = "1.0.0")
class CounterApp {
    @State var count: Int = 0
    @State var history: List<Int> = []

    @Computed var isPositive: Bool {
        return count > 0
    }

    @Watch(count)
    fun onCountChanged() {
        history = history + [count]
    }

    view {
        Column(spacing: 20) {
            // Title
            Text("LumiScript Counter")
                .fontSize(28)
                .fontWeight(FontWeight.bold)
                .color(Color.primary)

            // Count display
            Card(elevation: 4.0) {
                Column(spacing: 8) {
                    Text("${count}")
                        .fontSize(64)
                        .color(if isPositive { Color(0, 150, 0) } else { Color(200, 0, 0) })

                    Text(if count == 0 { "Start counting!" } else { "Keep going!" })
                        .fontSize(14)
                        .color(Color.gray)
                }
                .padding(32)
            }

            // Buttons
            Row(spacing: 16) {
                Button("− 1") { count -= 1 }
                    .style(width: 80, height: 44)

                Button("Reset") {
                    count = 0
                    history = []
                }
                .style(width: 80, height: 44)

                Button("+ 1") { count += 1 }
                    .style(width: 80, height: 44)
            }

            // History
            if history.isNotEmpty() {
                Text("History: ${history.joinToString(" → ")}")
                    .fontSize(12)
                    .color(Color.gray)
            }
        }
        .padding(24)
    }
}
