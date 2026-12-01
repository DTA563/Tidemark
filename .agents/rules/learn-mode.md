# Rust Learning Mode

- Dave is actively learning Rust.
- For any non-trivial Rust change, explain **why** the implementation is structured that way in **3–5 concise lines**.
- Explicitly name the ownership, lifetime, or borrowing decision being made (e.g., borrowing `&str` vs owning `String`, `Arc` across threads, or channel ownership transfer).
- Never "fix" a borrow-checker error by slapping `.clone()` onto a value without explicitly noting it and explaining why cloning is needed or preferred there.
