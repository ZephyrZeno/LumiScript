# LumiScript 语言规范

## 1. 概述

LumiScript 是 LumiOS 生态的原生编程语言，编译为原生机器码（ARM64/x86_64）。

**核心特性**：静态类型、空安全、声明式 UI、async/await、类型推断、零成本 C FFI。

## 2. 基本语法

### 2.1 变量声明

```lumiscript
var count: Int = 0       // 可变变量
let name: String = "Lux" // 不可变变量
var x = 42               // 类型推断
```

### 2.2 基本类型

| 类型 | 说明 | 默认值 |
|------|------|--------|
| `Int` | 64位整数 | `0` |
| `Float` | 64位浮点 | `0.0` |
| `Bool` | 布尔 | `false` |
| `String` | UTF-8 字符串 | `""` |
| `Void` | 无返回值 | — |
| `T?` | 可空类型 | `null` |
| `List<T>` | 动态数组 | `[]` |
| `Map<K, V>` | 哈希映射 | `{}` |

### 2.3 函数

```lumiscript
fun add(a: Int, b: Int): Int {
    return a + b
}

fun greet(name: String = "World"): String {
    return "Hello, ${name}!"
}

// 单表达式函数
fun square(x: Int): Int = x * x
```

### 2.4 控制流

```lumiscript
if x > 0 {
    print("positive")
} else {
    print("non-positive")
}

for item in list {
    print(item)
}

while condition {
    doSomething()
}

when value {
    is Int -> print("integer")
    is String -> print("string")
    else -> print("other")
}
```

## 3. 类与对象

### 3.1 类声明

```lumiscript
class Animal {
    var name: String
    var age: Int

    fun speak(): String {
        return "${name} says nothing"
    }
}

class Dog extends Animal {
    override fun speak(): String {
        return "${name} says woof!"
    }
}
```

### 3.2 数据类

```lumiscript
data class Point(x: Float, y: Float)
data class User(name: String, age: Int, email: String?)
```

自动生成：`equals()`、`hashCode()`、`toString()`、`copy()`。

### 3.3 扩展方法

```lumiscript
extension String {
    fun reversed(): String {
        // ...
    }

    fun toInt(): Int? {
        // ...
    }
}
```

## 4. 空安全

```lumiscript
var name: String? = null  // 可空
var age: Int = 0          // 不可空，编译器保证非 null

// 安全调用
let len = name?.length

// 空合并
let display = name ?? "Anonymous"

// 非空断言（可能 panic）
let forced = name!!
```

## 5. 异步编程

```lumiscript
async fun fetchData(url: String): String {
    let response = await http.get(url)
    return response.body
}

async fun main() {
    let data = await fetchData("https://api.example.com")
    print(data)
}
```

## 6. 声明式 UI

### 6.1 应用入口

```lumiscript
import lumi.app
import lumi.ui

@App(package = "com.example.counter", version = "1.0.0")
class CounterApp {
    @State var count: Int = 0

    view {
        Column(spacing: 16) {
            Text("Count: ${count}")
                .fontSize(24)
                .color(Color.primary)

            Row(spacing: 12) {
                Button("−") { count -= 1 }
                    .style(width: 48, height: 48)

                Button("+") { count += 1 }
                    .style(width: 48, height: 48)
            }
        }
        .padding(20)
    }
}
```

### 6.2 UI 组件

```lumiscript
component UserCard(user: User) {
    Card {
        Row(spacing: 12) {
            Avatar(user.avatar)
                .size(48)
            Column {
                Text(user.name).style(.headline)
                Text(user.email).style(.caption).color(Color.gray)
            }
        }
        .padding(16)
    }
}
```

### 6.3 状态管理

| 注解 | 说明 |
|------|------|
| `@State` | 可变状态，变化自动触发 UI 更新 |
| `@Computed` | 派生状态，依赖变化时自动重算 |
| `@Watch` | 监听状态变化，执行副作用 |

## 7. 模块系统

```lumiscript
import lumi.ui           // UI 组件库
import lumi.io            // IO 操作
import lumi.net           // 网络
import lumi.math          // 数学函数
import lumi.collections   // 集合工具
import lumi.async         // 异步运行时
import com.example.utils  // 第三方包
```

## 8. 标准库概览

### lumi.ui — UI 组件

| 组件 | 说明 |
|------|------|
| `Column` | 垂直布局 |
| `Row` | 水平布局 |
| `Stack` | 层叠布局 |
| `Text` | 文本显示 |
| `Button` | 按钮 |
| `TextField` | 文本输入 |
| `Image` | 图片显示 |
| `List` | 滚动列表 |
| `Card` | 卡片容器 |
| `Dialog` | 对话框 |
| `Avatar` | 头像 |
| `Icon` | 图标 |
| `Slider` | 滑块 |
| `Switch` | 开关 |
| `TabBar` | 标签栏 |
| `NavigationBar` | 导航栏 |
| `ScrollView` | 滚动视图 |

### lumi.io — IO 操作

```lumiscript
import lumi.io

let content = File.read("data.txt")
File.write("output.txt", content)
let files = Directory.list("/home/user")
```

### lumi.net — 网络

```lumiscript
import lumi.net

let resp = await Http.get("https://api.example.com/users")
let json = Json.parse(resp.body)
```

### lumi.math — 数学

```lumiscript
import lumi.math

let pi = Math.PI
let result = Math.sqrt(144.0)
let clamped = Math.clamp(value, 0.0, 1.0)
```

### lumi.collections — 集合

```lumiscript
import lumi.collections

let list = [1, 2, 3, 4, 5]
let filtered = list.filter { it > 2 }
let mapped = list.map { it * 2 }
let sum = list.reduce(0) { acc, x -> acc + x }
```

## 9. 项目结构

```
my-app/
├── project.toml          # 项目配置
├── src/
│   ├── main.ls           # 入口文件
│   ├── models/           # 数据模型
│   ├── views/            # UI 视图
│   └── services/         # 业务逻辑
├── resources/            # 资源文件
│   ├── images/
│   └── strings/
└── tests/                # 测试文件
```

### project.toml

```toml
[project]
name = "my-app"
package = "com.example.myapp"
version = "1.0.0"
author = "Developer"
type = "app"

[dependencies]
lumi-stdlib = "0.1"
```

### lumi.data — 数据持久化

```lumiscript
import lumi.data

// SharedPreferences (Key-Value)
let prefs = SharedPreferences("user_settings")
prefs.set("theme", "dark")
let theme: String = prefs.get("theme") ?? "light"

// SQLite 数据库
let db = Database.open("app.db")
db.execute("CREATE TABLE IF NOT EXISTS users (id INT, name TEXT)")
db.execute("INSERT INTO users VALUES (1, 'Alice')")
let rows = db.query("SELECT * FROM users")
for row in rows {
    print("${row["name"]}")
}

// JSON 序列化/反序列化
let user = User(name: "Bob", age: 25)
let json = Json.encode(user)       // -> '{"name":"Bob","age":25}'
let parsed: User = Json.decode(json)
```

### lumi.crypto — 加密

```lumiscript
import lumi.crypto

let hash = Crypto.sha256("hello world")
let encrypted = Crypto.aesEncrypt(data, key)
let decrypted = Crypto.aesDecrypt(encrypted, key)
let uuid = Crypto.uuid()
let random = Crypto.randomBytes(32)
```

### lumi.media — 多媒体

```lumiscript
import lumi.media

// 音频
let player = AudioPlayer("music.mp3")
player.play()
player.pause()
player.volume = 0.8

// 相机
let camera = Camera.open(facing: .back)
let photo = await camera.capture()
photo.save("photo.jpg")

// 视频
let video = VideoPlayer("clip.mp4")
video.play()
```

### lumi.animation — 动画

```lumiscript
import lumi.animation

// 属性动画
animate(duration: 0.3, curve: .easeInOut) {
    view.opacity = 1.0
    view.offset = Offset(0, 0)
}

// Spring 动画
spring(stiffness: 300, damping: 15) {
    card.scale = 1.0
}

// 过渡动画
transition(.slide, duration: 0.25) {
    navigator.push(DetailPage())
}
```

### lumi.platform — 平台 API

```lumiscript
import lumi.platform

// 设备信息
let info = Platform.deviceInfo
print("OS: ${info.os}, Model: ${info.model}")

// 剪贴板
Platform.clipboard.set("Hello")
let text = Platform.clipboard.get()

// 通知
Platform.notify(title: "Reminder", body: "Task completed!")

// 权限
let granted = await Platform.requestPermission(.camera)

// 打开 URL
Platform.openUrl("https://lumi.dev")
```

### lumi.test — 测试框架

```lumiscript
import lumi.test

@Test
fun testAddition() {
    assert(1 + 1 == 2)
}

@Test
fun testStringConcat() {
    let s = "Hello" + " World"
    assertEqual(s, "Hello World")
}

@Test(timeout: 5000)
async fun testNetworkCall() {
    let resp = await Http.get("https://api.example.com")
    assertEqual(resp.status, 200)
}

@BeforeEach
fun setup() {
    // runs before each test
}
```

### lumi.log — 日志

```lumiscript
import lumi.log

Log.debug("Debug message")
Log.info("User logged in: ${user.name}")
Log.warn("Disk space low")
Log.error("Failed to connect", error)
```

### lumi.concurrent — 并发

```lumiscript
import lumi.concurrent

// Channel 通信
let ch = Channel<Int>(capacity: 10)
async { ch.send(42) }
let value = await ch.receive()

// Mutex
let mutex = Mutex<List<String>>([])
await mutex.lock { list ->
    list.add("item")
}

// Timer
Timer.schedule(delay: 1000) {
    print("1 second later")
}

Timer.repeat(interval: 5000) {
    refreshData()
}
```

## 10. 错误处理

```lumiscript
// Result 类型
fun divide(a: Int, b: Int): Result<Float, String> {
    if b == 0 { return Err("Division by zero") }
    return Ok(a.toFloat() / b.toFloat())
}

// try-catch
try {
    let data = await fetchData()
    processData(data)
} catch (e: NetworkError) {
    Log.error("Network failed", e)
} catch (e: Exception) {
    Log.error("Unexpected", e)
} finally {
    cleanup()
}

// ? 运算符 (传播错误)
fun loadUser(id: Int): Result<User, Error> {
    let data = fetchUserData(id)?
    let user = parseUser(data)?
    return Ok(user)
}
```

## 11. 泛型

```lumiscript
fun <T: Comparable> max(a: T, b: T): T {
    return if a > b { a } else { b }
}

class Stack<T> {
    var items: List<T> = []

    fun push(item: T) { items = items + [item] }
    fun pop(): T? { return items.removeLast() }
    fun peek(): T? { return items.last() }
    let isEmpty: Bool { return items.isEmpty() }
}
```

## 12. 枚举

```lumiscript
enum Direction {
    case north, south, east, west

    fun opposite(): Direction {
        return when this {
            .north -> .south
            .south -> .north
            .east -> .west
            .west -> .east
        }
    }
}

// 关联值枚举
enum NetworkResult {
    case success(data: String)
    case failure(code: Int, message: String)
    case loading
}

let result = NetworkResult.success(data: "Hello")
when result {
    is .success(let data) -> print(data)
    is .failure(let code, let msg) -> print("Error $code: $msg")
    is .loading -> print("Loading...")
}
```

## 13. Trait / 接口

```lumiscript
trait Drawable {
    fun draw()
    fun bounds(): Rect
}

trait Clickable {
    fun onClick(handler: () -> Void)
}

class CustomButton implements Drawable, Clickable {
    override fun draw() { /* ... */ }
    override fun bounds(): Rect { return Rect(0, 0, 100, 44) }
    override fun onClick(handler: () -> Void) { /* ... */ }
}
```

## 14. 编译与运行

```bash
lumi build                         # 编译项目
lumi run                           # 编译并运行
lumi check                         # 仅类型检查
lumi fmt                           # 格式化代码
lumi test                          # 运行测试
lumi clean                         # 清理构建产物
lumi deps install                  # 安装依赖
lumi deps update                   # 更新依赖
```

## 15. 内置库速查

| 库 | 描述 | 关键类型 |
|---|---|---|
| `lumi.app` | 应用框架 | `@App`, `@State`, `@Computed`, `@Watch`, `Navigator`, `Route` |
| `lumi.ui` | UI 组件 | `Column`, `Row`, `Text`, `Button`, `Card`, `Image`, `TextField` |
| `lumi.io` | 文件 IO | `File`, `Directory`, `Path`, `FileStream` |
| `lumi.net` | 网络 | `Http`, `WebSocket`, `URL`, `Request`, `Response` |
| `lumi.data` | 数据持久化 | `Database`, `SharedPreferences`, `Json` |
| `lumi.math` | 数学 | `Math`, `Random`, `Vector2`, `Matrix` |
| `lumi.collections` | 集合工具 | `filter`, `map`, `reduce`, `sort`, `groupBy` |
| `lumi.async` | 异步运行时 | `Future`, `async/await`, `Dispatcher` |
| `lumi.concurrent` | 并发 | `Channel`, `Mutex`, `Timer`, `Semaphore` |
| `lumi.crypto` | 加密 | `Crypto`, `sha256`, `aesEncrypt`, `uuid` |
| `lumi.media` | 多媒体 | `AudioPlayer`, `Camera`, `VideoPlayer` |
| `lumi.animation` | 动画 | `animate`, `spring`, `transition` |
| `lumi.platform` | 平台 API | `Platform`, `clipboard`, `notify`, `permissions` |
| `lumi.test` | 测试 | `@Test`, `assert`, `assertEqual`, `@BeforeEach` |
| `lumi.log` | 日志 | `Log.debug/info/warn/error` |
