mod bindings {
    #![allow(unsafe_code, unreachable_pub, missing_debug_implementations)]
    #![allow(clippy::same_length_and_capacity)]

    wit_bindgen::generate!({
        path: "../maat-wasm/wit",
        world: "verifier",
    });

    struct Plugin;

    impl Guest for Plugin {
        fn verify(request: String) -> Result<String, String> {
            maat_wasm_example::respond(&request)
        }
    }

    export!(Plugin);
}
