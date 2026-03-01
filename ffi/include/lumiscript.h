/*
 * lumiscript.h — C FFI for the LumiScript VM
 *
 * Link against liblumivm_ffi.so (or .a) to use these functions.
 * The shell uses this to load and execute .lmpk LumiScript applications.
 */

#ifndef LUMISCRIPT_H
#define LUMISCRIPT_H

#ifdef __cplusplus
extern "C" {
#endif

#include <stdint.h>
#include <stddef.h>

/* Opaque VM handle */
typedef struct LumiVmHandle LumiVmHandle;

/* UI node info */
typedef struct {
    char *component;   /* Component name (free with lumi_str_free) */
    int   child_count; /* Number of children */
    int   prop_count;  /* Number of properties */
} LumiUiNodeInfo;

/* GC statistics */
typedef struct {
    int alive;
    int free_slots;
    int bytes;
} LumiGcStats;

/* ── Lifecycle ── */

/* Create a VM from LSBC bytecode. Returns NULL on failure. */
LumiVmHandle *lumi_vm_new(const uint8_t *data, size_t len);

/* Free a VM instance. */
void lumi_vm_free(LumiVmHandle *handle);

/* ── Execution ── */

/* Run the entry function. Returns 0 on success, -1 on error. */
int lumi_vm_run(LumiVmHandle *handle);

/* Run as app: entry + instantiate @App class + call view(). Returns 0/-1. */
int lumi_vm_run_app(LumiVmHandle *handle);

/* Call a named function (no args). Returns 0/-1. */
int lumi_vm_call(LumiVmHandle *handle, const char *func_name);

/* Call a named function with a string argument. Returns 0/-1. */
int lumi_vm_call_str(LumiVmHandle *handle, const char *func_name, const char *arg);

/* Call a named function with x,y coordinates (for click events). Returns 0/-1. */
int lumi_vm_call_xy(LumiVmHandle *handle, const char *func_name, double x, double y);

/* ── UI Tree Access ── */

/* Check if the VM has a UI tree. Returns 1 if yes, 0 if no. */
int lumi_vm_has_ui(LumiVmHandle *handle);

/* Get root node ID. Returns -1 if no UI tree. */
int32_t lumi_vm_ui_root(LumiVmHandle *handle);

/* Get component type name of a UI node. Free with lumi_str_free. */
char *lumi_vm_ui_node_type(LumiVmHandle *handle, uint32_t node_id);

/* Get UI node info. component must be freed with lumi_str_free. */
LumiUiNodeInfo lumi_vm_ui_node_info(LumiVmHandle *handle, uint32_t node_id);

/* Get nth child node ID. Returns -1 if out of bounds. */
int32_t lumi_vm_ui_child(LumiVmHandle *handle, uint32_t node_id, int index);

/* Get string property. Caller must free with lumi_str_free. Returns NULL if missing. */
char *lumi_vm_ui_prop_str(LumiVmHandle *handle, uint32_t node_id, const char *prop_name);

/* Get numeric property. Returns default_val if missing. */
double lumi_vm_ui_prop_num(LumiVmHandle *handle, uint32_t node_id, const char *prop_name, double default_val);

/* Get boolean property. Returns default_val if missing. */
int lumi_vm_ui_prop_bool(LumiVmHandle *handle, uint32_t node_id, const char *prop_name, int default_val);

/* Get all property names as newline-separated string. Free with lumi_str_free. */
char *lumi_vm_ui_prop_names(LumiVmHandle *handle, uint32_t node_id);

/* ── Debug ── */

/* Dump UI tree as string. Free with lumi_str_free. */
char *lumi_vm_dump_ui(LumiVmHandle *handle);

/* Get GC stats. */
LumiGcStats lumi_vm_gc_stats(LumiVmHandle *handle);

/* ── Utility ── */

/* Free a string returned by lumi_vm_* functions. */
void lumi_str_free(char *s);

/* Get version string. Do NOT free. */
const char *lumi_vm_version(void);

#ifdef __cplusplus
}
#endif

#endif /* LUMISCRIPT_H */
