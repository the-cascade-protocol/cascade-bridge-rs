/* tslint:disable */
/* eslint-disable */

export interface Finding {
    /** The gap the value fell in, an IRI. */
    gap: string;
    /** The record's selector in the document, and the value's JSON Pointer from there. */
    record: string;
    at: string;
    /** What was found there, as an N-Triples term. */
    value?: string;
}

export interface Conversion {
    /** The graph as N-Triples. */
    graph: Uint8Array;
    triples: number;
    records: number;
    findings: Finding[];
    /** Behaviour the converter does not have yet that the document called for, and how often. */
    notBuilt: Map<string, number>;
    /** Each stage and the seconds it took. */
    timings: Map<string, number>;
}



/**
 * The FHIR R4 adapter.
 */
export class FhirR4 {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Converts one document.
     */
    convert(document: Uint8Array): Conversion;
    /**
     * Makes the adapter from its files, each file's text under its name.
     */
    constructor(files: Map<string, string>);
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_fhirr4_free: (a: number, b: number) => void;
    readonly fhirr4_convert: (a: number, b: number, c: number) => [number, number, number];
    readonly fhirr4_new: (a: any) => [number, number, number];
    readonly wasm_bindgen_751704b9073f9cd0___convert__closures_____invoke___js_sys_6672d3f8d330cfa5___Function_fn_wasm_bindgen_751704b9073f9cd0___JsValue_____wasm_bindgen_751704b9073f9cd0___sys__Undefined___js_sys_6672d3f8d330cfa5___Function_fn_wasm_bindgen_751704b9073f9cd0___JsValue_____wasm_bindgen_751704b9073f9cd0___sys__Undefined_______true_: (a: number, b: number, c: any, d: any) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
