//! Mark-Sweep Garbage Collector for the LumiScript VM
//!
//! Manages heap-allocated objects (instances, lists, maps, closures, UI nodes).
//! Uses a simple mark-sweep algorithm with generational hints for future optimization.

use lumi_bytecode::value::{HeapObject, Value};

/// GC-managed heap
pub struct Heap {
    /// All heap objects
    objects: Vec<Option<HeapObject>>,
    /// Mark bits (parallel to objects)
    marks: Vec<bool>,
    /// Free list (indices of None slots)
    free_list: Vec<u32>,
    /// Total bytes allocated (approximate)
    bytes_allocated: usize,
    /// Threshold to trigger next GC
    next_gc: usize,
}

impl Heap {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            marks: Vec::new(),
            free_list: Vec::new(),
            bytes_allocated: 0,
            next_gc: 1024 * 64, // 64KB initial threshold
        }
    }

    /// Allocate a new object, return its ObjRef index
    pub fn alloc(&mut self, obj: HeapObject) -> u32 {
        let size = Self::obj_size(&obj);
        self.bytes_allocated += size;

        if let Some(idx) = self.free_list.pop() {
            self.objects[idx as usize] = Some(obj);
            self.marks[idx as usize] = false;
            return idx;
        }

        let idx = self.objects.len() as u32;
        self.objects.push(Some(obj));
        self.marks.push(false);
        idx
    }

    /// Get a reference to a heap object
    pub fn get(&self, idx: u32) -> Option<&HeapObject> {
        self.objects.get(idx as usize).and_then(|o| o.as_ref())
    }

    /// Get a mutable reference to a heap object
    pub fn get_mut(&mut self, idx: u32) -> Option<&mut HeapObject> {
        self.objects.get_mut(idx as usize).and_then(|o| o.as_mut())
    }

    /// Check if GC should run
    pub fn should_gc(&self) -> bool {
        self.bytes_allocated >= self.next_gc
    }

    /// Mark phase: mark an object and its references
    pub fn mark(&mut self, idx: u32) {
        let i = idx as usize;
        if i >= self.marks.len() || self.marks[i] {
            return;
        }
        self.marks[i] = true;

        // Trace references
        let refs: Vec<u32> = if let Some(obj) = &self.objects[i] {
            Self::collect_refs(obj)
        } else {
            vec![]
        };
        for r in refs {
            self.mark(r);
        }
    }

    /// Mark a value (if it's an ObjRef)
    pub fn mark_value(&mut self, val: &Value) {
        if let Value::ObjRef(idx) = val {
            self.mark(*idx);
        }
    }

    /// Sweep phase: free unmarked objects
    pub fn sweep(&mut self) {
        for i in 0..self.objects.len() {
            if self.marks[i] {
                self.marks[i] = false; // reset for next cycle
            } else if self.objects[i].is_some() {
                if let Some(ref obj) = self.objects[i] {
                    self.bytes_allocated = self.bytes_allocated.saturating_sub(Self::obj_size(obj));
                }
                self.objects[i] = None;
                self.free_list.push(i as u32);
            }
        }
        // Grow threshold
        self.next_gc = (self.bytes_allocated * 2).max(1024 * 64);
    }

    /// Collect all ObjRef indices referenced by an object
    fn collect_refs(obj: &HeapObject) -> Vec<u32> {
        let mut refs = vec![];
        match obj {
            HeapObject::Instance { fields, .. } => {
                for v in fields.values() {
                    if let Value::ObjRef(r) = v {
                        refs.push(*r);
                    }
                }
            }
            HeapObject::List(items) => {
                for v in items {
                    if let Value::ObjRef(r) = v {
                        refs.push(*r);
                    }
                }
            }
            HeapObject::Map(pairs) => {
                for (k, v) in pairs {
                    if let Value::ObjRef(r) = k {
                        refs.push(*r);
                    }
                    if let Value::ObjRef(r) = v {
                        refs.push(*r);
                    }
                }
            }
            HeapObject::Closure { upvalues, .. } => {
                for v in upvalues {
                    if let Value::ObjRef(r) = v {
                        refs.push(*r);
                    }
                }
            }
            HeapObject::BoundMethod { receiver, .. } => {
                if let Value::ObjRef(r) = receiver {
                    refs.push(*r);
                }
            }
            HeapObject::NativeNamespace { .. } => {}
            HeapObject::UiNode {
                children,
                props,
                event_handlers,
                ..
            } => {
                refs.extend(children.iter().copied());
                for v in props.values() {
                    if let Value::ObjRef(r) = v {
                        refs.push(*r);
                    }
                }
                for v in event_handlers.values() {
                    if let Value::ObjRef(r) = v {
                        refs.push(*r);
                    }
                }
            }
        }
        refs
    }

    fn obj_size(obj: &HeapObject) -> usize {
        match obj {
            HeapObject::Instance { fields, .. } => 64 + fields.len() * 48,
            HeapObject::List(items) => 32 + items.len() * 16,
            HeapObject::Map(pairs) => 32 + pairs.len() * 32,
            HeapObject::Closure { upvalues, .. } => 32 + upvalues.len() * 16,
            HeapObject::BoundMethod { .. } => 48,
            HeapObject::NativeNamespace { .. } => 32,
            HeapObject::UiNode {
                props,
                children,
                event_handlers,
                ..
            } => 64 + props.len() * 48 + children.len() * 4 + event_handlers.len() * 48,
        }
    }

    /// Stats for debugging
    pub fn stats(&self) -> (usize, usize, usize) {
        let alive = self.objects.iter().filter(|o| o.is_some()).count();
        (alive, self.free_list.len(), self.bytes_allocated)
    }
}
