# 📏 Rule Card: 穷尽解构 (Exhaustive Destructuring)
> 來源：A. Vandecrème, "In praise of exhaustive destructuring" (2026-07-12)[reference:0]

## 核心原则
1. **禁用 `..` 语法糖**：解构项目自有 `struct` 时，必须逐字段列出；未使用的字段显式写 `field: _`[reference:1]。
2. **强制编译器介入**：当结构体新增字段时，所有解构点必须产生 `E0027` 编译错误，以此强制开发者审视新字段的传播与影响[reference:2]。
3. **枚举匹配**：`match` 必须显式列出所有 `variant`，禁止使用 `_ =>` 兜底[reference:3]。

## 允许的例外
- **外部库的 `#[non_exhaustive]` 枚举**：必须使用通配臂，但需映射到明确的 `Error` 变体，严禁静默忽略。
- **内部演进**：`arctypon-abi` 对外的枚举同样标记 `#[non_exhaustive]`，内部处理仍遵循穷尽原则。

## Lint 辅助
- 启用 `clippy::wildcard_enum_match_arm` 与 `clippy::match_wildcard_for_single_variants`（deny 级别）[reference:4]。
