// lumi.ui — LumiScript UI Component Library
// 声明式 UI 组件，编译为原生 LumiOS 渲染指令

// ===== Layout Components =====

component Column(spacing: Int = 0, padding: Int = 0) {
    // Vertical layout container
}

component Row(spacing: Int = 0, padding: Int = 0) {
    // Horizontal layout container
}

component Stack(alignment: Alignment = Alignment.center) {
    // Layered/overlay layout
}

component ScrollView(direction: Direction = Direction.vertical) {
    // Scrollable container
}

component Grid(columns: Int = 2, spacing: Int = 8) {
    // Grid layout
}

// ===== Display Components =====

component Text(content: String) {
    var fontSize: Float = 16.0
    var color: Color = Color.primary
    var fontWeight: FontWeight = FontWeight.normal
    var maxLines: Int? = null

    fun style(preset: TextStyle): Text {
        // Apply preset style
        return this
    }
}

component Image(source: String) {
    var width: Float? = null
    var height: Float? = null
    var contentMode: ContentMode = ContentMode.fit

    fun size(w: Float, h: Float): Image {
        width = w; height = h
        return this
    }
}

component Icon(name: String) {
    var size: Float = 24.0
    var color: Color = Color.primary
}

component Avatar(url: String) {
    var size: Float = 40.0

    fun size(s: Float): Avatar {
        size = s
        return this
    }
}

// ===== Interactive Components =====

component Button(label: String, onClick: () -> Void) {
    var width: Float? = null
    var height: Float? = null
    var enabled: Bool = true
    var style: ButtonStyle = ButtonStyle.filled
    var glassTone: GlassTone = GlassTone.regular
    var glassHighlight: Float = 0.28
    var glassRefraction: Float = 0.18
    var glassNoise: Float = 0.08
    var cornerSmoothness: Float = 0.96
}

component TextField(placeholder: String = "") {
    @State var text: String = ""
    var onChanged: ((String) -> Void)? = null
    var onSubmit: (() -> Void)? = null
    var keyboardType: KeyboardType = KeyboardType.text
}

component Switch(checked: Bool, onToggle: (Bool) -> Void) {
    // Toggle switch
}

component Slider(value: Float, min: Float = 0.0, max: Float = 1.0, onChange: (Float) -> Void) {
    // Slider control
}

// ===== Container Components =====

component Card(elevation: Float = 2.0) {
    var cornerRadius: Float = 12.0
    var padding: Float = 16.0
    var blurRadius: Float = 28.0
    var saturation: Float = 1.6
    var glassTone: GlassTone = GlassTone.regular
    var glassHighlight: Float = 0.32
    var glassRefraction: Float = 0.24
    var glassNoise: Float = 0.10
    var cornerSmoothness: Float = 0.98
}

component Dialog(title: String, visible: Bool) {
    var onDismiss: (() -> Void)? = null
    var glassTone: GlassTone = GlassTone.thick
}

component BottomSheet(visible: Bool) {
    var onDismiss: (() -> Void)? = null
    var glassTone: GlassTone = GlassTone.thick
}

// ===== Navigation Components =====

component NavigationBar(title: String) {
    var leading: View? = null
    var trailing: View? = null
    var glassTone: GlassTone = GlassTone.thick
    var glassHighlight: Float = 0.36
    var glassRefraction: Float = 0.30
    var cornerSmoothness: Float = 1.0
}

component TabBar(selectedIndex: Int, onSelect: (Int) -> Void) {
    // Tab bar
}

component GlassPill(text: String) {
    var accent: Color = Color.primary
    var glassTone: GlassTone = GlassTone.ultraThin
}

component StatusStrip(leading: String, center: String, trailing: String) {
    var glassTone: GlassTone = GlassTone.ultraThin
}

component NavigationDock(selectedIndex: Int, onSelect: (Int) -> Void) {
    var glassTone: GlassTone = GlassTone.thick
}

component List(items: List<Any>, builder: (Any) -> View) {
    // Scrollable list with item recycling
}

// ===== Enums =====

data class Color(r: Int, g: Int, b: Int, a: Int = 255) {
    // Predefined colors
}

data class Alignment(horizontal: Float, vertical: Float)

data class Direction(value: Int)

data class TextStyle(name: String)

data class FontWeight(value: Int)

data class ContentMode(value: Int)

data class ButtonStyle(value: Int)

data class KeyboardType(value: Int)

data class LiquidGlassProfile(
    highlight: Float,
    refraction: Float,
    noise: Float,
    chromatic: Float,
    cornerSoftness: Float
)

enum GlassTone {
    ultraThin, thin, regular, thick, chromatic
}
