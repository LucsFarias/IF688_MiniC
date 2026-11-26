# O MiniC antes dos ADTs

Commit de referência: `c15ae02` (“docs: add Mini-C current architecture and next steps planning”).

Esse commit em si só acrescenta documentação. O que importa é o **repositório inteiro naquele ponto**: o MiniC já compilava, parseava, checava tipos, interpretava e tinha um gerador de código intermediário (TAC). Nada disso foi escrito nesta entrega. ADTs e `match` ainda não existiam.

Este texto fica no léxico, no parser e na AST. As fases seguintes existem e estão nomeadas no fim, só para você situar o pipeline se o professor perguntar.

Leia antes [01-rust-e-nom.md](01-rust-e-nom.md) se `enum`, `Box` ou `IResult` ainda estiverem opacos.

## O que a linguagem era

Um programa MiniC, naquele commit, era **só uma lista de funções**. Não havia declaração no topo do arquivo além de função. A execução começa em `void main()`.

Tipos de usuário: `int`, `float`, `bool`, `str`, `void` (só como retorno) e array `T[]` / `T[][]`.

Statements: declaração com inicialização obrigatória (`int x = 1;`), atribuição, bloco `{ ... }`, chamada, `if`/`else` (os dois ramos são blocos), `while`, `return`.

Expressões: literais, identificadores, aritmética, comparação, `and`/`or`/`!`, chamada, literal de array, indexação `a[i]`.

A descrição voltada ao usuário está em [docs/01-language.md](../01-language.md). A gramática “de verdade” é o código em `src/parser/`.

## Pipeline (onde cada fase mora)

```mermaid
flowchart TD
    src["arquivo .minic"] --> main["src/main.rs"]
    main --> parser["parser::program"]
    parser --> unchecked["UncheckedProgram  Ty = ()"]
    unchecked --> tc["semantic::type_check"]
    tc --> checked["CheckedProgram  Ty = Type"]
    checked --> run["interpreter::interpret  flag --run"]
    checked --> check["mensagem well-typed  flag --check"]
    tac["codegen/tac_code_gen.rs"] -.-> checked
```



`src/main.rs` naquele commit:

1. lê o arquivo;
2. chama `program(&source)` e **descarta o resto da string** (`Ok((_, prog))`);
3. chama `type_check`;
4. `--check` só imprime que está bem tipado; `--run` interpreta.

O passo 2 é o buraco que a Pessoa 2 fecha. Se o parser parasse no meio do arquivo, o que sobrava era ignorado e o programa parcial seguia para o type checker.

O TAC (`src/codegen/tac_code_gen.rs`) não entra nesse `main`. É um backend separado, já esboçado, com vários `todo!()`. Não faz parte do caminho `--check` / `--run`.

## Não há analisador léxico separado

Num compilador de livro, o lexer entrega tokens (`INT`, `IDENT`, `PLUS`) e o parser só vê tokens. Aqui as duas fases estão fundidas: cada regra do `nom` olha a string direto.

O que faz o papel de “token” são dois arquivos:

- `[src/parser/literals.rs](../../src/parser/literals.rs)` — `true`/`false`, inteiro, float, string com escapes. A ordem no `alt` é booleano, depois inteiro, depois float, porque `42` e `42.0` começam igual e o primeiro que casar ganha.
- `[src/parser/identifiers.rs](../../src/parser/identifiers.rs)` — letra ou `_`, depois letras, dígitos ou `_`. Em seguida `verify` rejeita a lista `RESERVED`.

Na base, `RESERVED` era:

```text
true, false, int, float, bool, str, void, return
```

`if`, `while`, `and`, `or` **não** estão nessa lista. Eles são reconhecidos por `tag("if")` etc. nas regras que precisam deles. Um identificador chamado `if` pode, portanto, passar por `identifier` — a proteção é a ordem do `alt` nas regras que disputam esse prefixo, não a tabela de reservadas. `type` e `match` também não eram reservadas ainda.

Espaço em branco não vira token. Cada regra come os espaços que vêm antes do que ela quer, com `multispace0`.

## Como a precedência está escrita

Tudo em `[src/parser/expressions.rs](../../src/parser/expressions.rs)`. Não há tabela de precedência. Cada nível chama o nível mais apertado para os operandos:

```text
expression → logical_or → logical_and → logical_not
          → relational → additive → multiplicative
          → unary → primary → atom
```

`1 + 2 * 3` vira `Add(1, Mul(2, 3))` porque `additive` pede um `multiplicative` de cada lado, e `multiplicative` é quem enxerga o `*`.

Operadores no mesmo nível são associativos à esquerda por um `loop` que acumula: `1 - 2 - 3` vira `Sub(Sub(1, 2), 3)`. Recursão à direita teria invertido isso.

`atom` é o fundo da cadeia. Na base, nesta ordem:

1. literal
2. chamada `nome(args)` (`parse_call`)
3. literal de array `[...]`
4. identificador
5. expressão entre parênteses

`primary` é `atom` seguido de zero ou mais `[índice]`.

`parse_call` e `identifier` não olham se a primeira letra é maiúscula. Na base isso não importa: não existe construtor. Vai importar quando a Pessoa 4 colocar `Construct` **antes** de `parse_call`, senão `Some(42)` vira chamada de função.

## Funções e o programa

`[src/parser/functions.rs](../../src/parser/functions.rs)`:

- `type_name` — `int`, `float`, `bool`, `str`, `void`, e as formas `T[]` / `T[][]`. As de duas dimensões vêm primeiro no `alt`, senão `int[][]` seria lido como `int[]` e sobraria um `[]`.
- `param` — `Type nome`. Devolve o par `(nome, tipo)`.
- `fun_decl` — `TipoRetorno nome(params) statement`. O corpo é um statement qualquer; na prática, um bloco.

`[src/parser/program.rs](../../src/parser/program.rs)` na base era isto, inteiro:

```rust
pub fn program(input: &str) -> IResult<&str, UncheckedProgram> {
    map(many0(fun_decl), |functions| Program { functions })(input)
}
```

`many0` repete `fun_decl` até falhar e junta o `Vec`. Programa vazio é sintaticamente válido. Exigir `main` é trabalho do type checker, não do parser.

Statements ficam em `[src/parser/statements.rs](../../src/parser/statements.rs)`: bloco, `if`, `while`, `return`, declaração, chamada, atribuição. Declaração vem antes de atribuição no `alt` porque as duas podem começar com um nome.

O módulo `[src/parser/mod.rs](../../src/parser/mod.rs)` só declara esses submódulos e reexporta as funções públicas. Na base eram seis arquivos: `literals`, `identifiers`, `expressions`, `statements`, `functions`, `program`.

## A AST da base

Tudo em `[src/ir/ast.rs](../../src/ir/ast.rs)`. Naquele commit, os tipos eram:

- `Type` — `Unit` (é o `void`), `Int`, `Float`, `Bool`, `Str`, `Array(Box<Type>)`, `Fun(Vec<Type>, Box<Type>)`, `Any`. `Any` existe só para a stdlib (`print` aceita qualquer coisa). Não havia `Named`.
- `Literal` — `Int(i64)`, `Float(f64)`, `Str(String)`, `Bool(bool)`.
- `Expr<Ty>` — literal, ident, unário, aritmética, comparação, `Not`/`And`/`Or`, `Call`, `ArrayLit`, `Index`. Sem `Construct` e sem `Match`.
- `ExprD<Ty>` — `{ exp, ty }`. O parser sempre grava `ty: ()`.
- `Statement<Ty>` — `Decl`, `Assign`, `Block`, `Call`, `If`, `While`, `Return`.
- `FunDecl<Ty>` — nome, parâmetros `(String, Type)`, tipo de retorno, corpo.
- `Program<Ty>` — **só** `functions: Vec<FunDecl<Ty>>`.

“AST não tipada” = `UncheckedProgram` = `Program<()>`. “AST decorada” = `CheckedProgram` = `Program<Type>`, a mesma forma com `ty` preenchido pelo type checker. O parser não infere nada.

## O que existe e este texto não abre

Para a apresentação, basta saber que estão lá e que a entrega 1 não mexe na lógica deles:


| Pasta                          | Papel                                                                                                                 |
| ------------------------------ | --------------------------------------------------------------------------------------------------------------------- |
| `src/semantic/type_checker.rs` | percorre a AST, confere declarações, chamadas, `return` e a existência de `main`; devolve a AST com `Type` em cada nó |
| `src/interpreter/`             | executa a AST já checada                                                                                              |
| `src/environment/`             | mapa nome → valor (ou tipo), o ambiente das duas fases acima                                                          |
| `src/stdlib/`                  | `print` e funções matemáticas, registradas como nativas                                                               |
| `src/codegen/tac_code_gen.rs`  | esboço de código de três endereços; vários braços são `todo!()`                                                       |
| `tests/`                       | testes de parser, programa, type checker, interpretador e CLI                                                         |


O contrato que a entrega 1 altera é só a fronteira texto → AST: o que `program` aceita e que nós a AST é capaz de representar.