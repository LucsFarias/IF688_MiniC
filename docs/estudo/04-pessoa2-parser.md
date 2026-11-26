# Pessoa 2 — o parser passa a ler `type` e a exigir o arquivo inteiro

Commit: `35fd6bb` (“feat(parser) : parse ADT declarations and consume the full source file”).

Depende da AST da Pessoa 1 (`AdtDecl`, `VariantDecl`, `Program.types`). O que este commit faz cabe em quatro mudanças de comportamento. Os itens abaixo desfazem as frases curtas.

### O que este commit **não** faz: `match` e `Construct`

Na AST da Pessoa 1 existem dois nós de **expressão** que este parser ainda não constrói:

- `Expr::Match` — o `match (s) { Circle(r) => ...; }` do MiniC. Pessoa 3.
- `Expr::Construct` — usar o construtor como valor, `Circle(3)` ou `Red`. Pessoa 4.

A palavra `match` até entra em `RESERVED` aqui (item 3), mas nenhuma regra lê um `match (...) { ... }`. `type Color = Red | Green;` **é** deste commit; `print(Red)` como construtor **não** é.

### 1. `type Nome = ...;` vira um `AdtDecl` — a Pessoa 1 não fez isso

A Pessoa 1 **definiu** o struct `AdtDecl` em Rust: o formato do nó. Ninguém ainda lia o texto MiniC e montava esse nó.

Este commit é o **parser**: vê `type Color = Red | Green;` no arquivo e **constrói** um `AdtDecl { name: "Color", ... }`. Sem isso, o tipo existia na árvore mas o vetor `Program.types` ficava sempre vazio (o remendo da Pessoa 1).

### 2. Um programa pode misturar `type` e funções

Antes o topo era só `many0(fun_decl)`. Agora `type ...;` e `void main() { ... }` podem coexistir no mesmo arquivo.

### 3. `type` e `match` deixam de ser identificadores

No MiniC, identificador é nome de variável, parâmetro, função, tipo definido pelo usuário, variante — o que `identifier` aceita: letras, dígitos, `_`, **desde que não esteja em** `RESERVED`.

Antes, `"type"` e `"match"` **não** estavam nessa lista. Então `int type = 1;` era um programa sintaticamente possível: `type` era um nome como `x`. A regra `identifier("type")` tinha sucesso.

Depois deste commit, `identifier` rejeita as duas palavras. Elas passam a ser **palavras-chave**, como `return` e `int`. Você não nomeia variável `type`. A declaração `type Color = ...` é reconhecida por `tag("type")` (texto fixo), não porque `type` seja um identificador.

### 4. A CLI recusa lixo no final

CLI = o programa `mini_c --check arquivo.minic` em `[src/main.rs](../../src/main.rs)`.

O parser devolve `Ok((resto, árvore))`. `resto` é o que **não foi lido**. Antes a CLI fazia `Ok((_, prog))`: o `_` joga o resto fora. Se o arquivo era

```text
void main() {}
def foo(
```

`program` lia o `main` e parava no `def` (não é função). Sucesso, com `def foo(` no resto. A CLI **ignorava** esse resto e seguia para o type checker. “Lixo no final” = texto que o parser não reconheceu e mesmo assim o arquivo era tratado como programa válido.

Agora a CLI usa `all_consuming(program)`: se sobrar qualquer coisa além de espaço, é **Parse error**.

Gramática que isto implementa, de [docs/12-sintaxe-adt.md](../12-sintaxe-adt.md):

```ebnf
decl     = adt_decl | fun_decl ;
adt_decl = "type" ident "=" variant { "|" variant } ";" ;
variant  = ident [ "(" type_name { "," type_name } ")" ] ;
```

```mermaid
flowchart TD
    program --> many["many0 de decl, depois espaços finais"]
    many --> decl
    decl --> adt["adt_decl"]
    decl --> fun["fun_decl"]
    adt --> kw["tag type"]
    kw --> nome["identifier"]
    nome --> eq["="]
    eq --> vars["uma ou mais variant separadas por |"]
    vars --> semi[";"]
    vars --> uniq["verify: nomes de variante únicos"]
```



## 1. `type` e `match` em `RESERVED`

Arquivo: `[src/parser/identifiers.rs](../../src/parser/identifiers.rs)`.

`identifier` já rejeitava palavras da lista `RESERVED` via `verify`. Entraram duas strings: `"type"` e `"match"`.

`tag("texto")` tenta casar essa sequência exata de caracteres no início do que ainda falta ler.

`tag("type")` na entrada `"type Shape = Red;"` consome `type` e deixa `" Shape = Red;"`. Se a entrada for `"int main()"` ou `"Type Shape"` (T maiúsculo), falha: não é exatamente `type`.

Isso é decisão léxica, não sintática. `adt_decl` reconhece a palavra `type` com `tag("type")`, não com `identifier`. A lista existe para o caminho contrário: ninguém declara uma variável, um parâmetro ou uma função chamada `type` ou `match`, porque essas regras usam `identifier`.

`"match"` entra neste commit mesmo sem nenhum parser de `match` ainda. A Pessoa 3 vai precisar da palavra reservada, e a lista é uma linha só. Dois commits editando o mesmo array em paralelo conflitam. A Pessoa 3 não deve mexer nessa linha de novo.

`Some`, `None`, `Red` não são reservadas. Continuam sendo identificadores. A convenção “maiúscula = construtor” não mora aqui.

As seções seguintes seguem a ordem da chamada: `program` no topo, depois `adt_decl` / `variant` em `types.rs`.

## 2. `program` mistura os dois tipos de declaração

`[src/parser/program.rs](../../src/parser/program.rs)` deixou de ser `many0(fun_decl)`.

- UncheckedProgram = ainda não passou pela checagem de tipos
  > São duas fases depois de o texto já ter virado árvore.
  >
  > 1. Parse — o fonte vira AST. Resultado: `UncheckedProgram`. A estrutura já está toda lá (`type Shape`, `void main`, `1 + 2`). Só não se sabe ainda se os tipos batem.
  > 2. Type check — percorre essa AST e preenche/confere tipos. Resultado: `CheckedProgram`. Aí `1 + 2` fica marcado como `int`, `Shape s` tem que existir, etc.

```rust
// Enum local: uma declaração do arquivo é tipo ou função. Fora daqui só existe UncheckedProgram.
enum Decl {
    // Caso produzido por adt_decl (seção 3), quando a linha começa com type.
    Adt(AdtDecl),
    // Caso produzido por fun_decl, quando a linha é uma função (void main, int add, ...).
    Fun(UncheckedFunDecl),
}

// Lê uma declaração (unidade da gramática, até um ";") no ponto atual da string.
fn decl(input: &str) -> IResult<&str, Decl> {
    // Tenta adt_decl e envelopa em Decl::Adt; se falhar, tenta fun_decl e envelopa em Decl::Fun.
    alt((map(adt_decl, Decl::Adt), map(fun_decl, Decl::Fun)))(input)
}

// Ponto de entrada do parser: o arquivo inteiro vira UncheckedProgram.
pub fn program(input: &str) -> IResult<&str, UncheckedProgram> {
    // Converte a lista de Decl no struct Program { types, functions }.
    map(
        // Repete decl (com espaços no meio) e come o newline/espaços do fim do arquivo.
        terminated(many0(preceded(multispace0, decl)), multispace0),
        // Closure (lambda func): recebe o Vec<Decl> que o many0 montou.
        |decls| {
            // Vetor de ADTs, na ordem em que apareceram no fonte.
            let mut types = Vec::new();
            // Vetor de funções, na ordem em que apareceram no fonte.
            let mut functions = Vec::new();
            // Percorre cada declaração já parseada.
            for d in decls {
                // Encaminha o nó para o vetor certo.
                match d {
                    // type ... ;  →  program.types
                    Decl::Adt(a) => types.push(a),
                    // int f() { }  →  program.functions
                    Decl::Fun(f) => functions.push(f),
                // Fecha o match.
                }
            // Fecha o for.
            }
            // AST de topo: os dois vetores. Ordem cruzada type/função não vira um índice único.
            Program { types, functions }
        // Fecha a closure |decls|.
        },
    // Aplica o parser-mapa à string de entrada do arquivo.
    )(input)
// Fecha program.
}
```

## 3. `src/parser/types.rs` — arquivo novo

É o que `decl` chama quando a linha começa com `type`. Este arquivo lê **uma linha** MiniC deste tipo e monta os nós da Pessoa 1:

```c
type Shape = Circle(int) | Rectangle(int, int);
```

Duas funções, na ordem da chamada:

- `adt_decl` — a declaração inteira: `type`, o nome, o `=`, as variantes, o `;`
- `variant` — um pedaço entre `|`, chamado **de dentro** de `adt_decl`: `Circle(int)` ou `Red`

Nada aqui lê `match` nem `Circle(3)` como valor. Só a **declaração** do tipo.

Cada função tem o tipo `IResult<&str, T>`: recebe o texto que ainda falta, devolve o resto + o nó. O `?` em cada linha significa: se esta peça falhar, a função inteira falha.

### Combinadores que aparecem (lembrete)


| No código                        | Em português                                                               |
| -------------------------------- | -------------------------------------------------------------------------- |
| `preceded(a, b)`                 | come `a`, depois lê `b`, **fica com** `b`. `a` quase sempre é espaço       |
| `tag("type")` / `char('=')`      | essa palavra / esse caractere, exato                                       |
| `opt(p)`                         | tenta `p`; se não der, `None` (não é erro)                                 |
| `delimited(abre, miolo, fecha)`  | `(`, depois a lista, depois `)` — devolve só o miolo                       |
| `separated_list0(vírgula, item)` | zero ou mais itens separados por vírgula                                   |
| `separated_list1(barra, item)`   | **um ou mais** itens separados por `|`                                     |
| `verify(parser, teste)`          | parseia, depois aplica um teste no valor; se o teste falhar, o parse falha |


`multispace0` = zero ou mais espaços/newlines. `multispace1` = **pelo menos um** espaço.

### `adt_decl` — a declaração inteira

Começa quando `decl` vê `type`. Depois do `=` chama `variant` (subseção seguinte) para cada construtor.

```rust
// Lê "type Nome = Variante | Variante(...);" e monta um AdtDecl.
pub fn adt_decl(input: &str) -> IResult<&str, AdtDecl> {

    // Pula espaços e exige a palavra exata "type". O _ descarta o texto "type".
    let (rest, _) = preceded(multispace0, tag("type"))(input)?; // ? faz parar se falhar

    // Exige pelo menos um espaço e lê o nome do ADT (Shape). typeColor falha aqui.
    // identifier: letra ou _, depois letras/dígitos/_, desde que não esteja em RESERVED
    let (rest, name) = preceded(multispace1, identifier)(rest)?; 

    // Pula espaços e exige o '='.
    let (rest, _) = preceded(multispace0, char('='))(rest)?;
    // verify: depois de parsear a lista, falha se has_unique_names for falso (A | A(int)).
    let (rest, variants) = verify(
        // Um ou mais variant separados por '|'. Zero variantes (type Vazio = ;) falha.
        separated_list1(preceded(multispace0, char('|')), variant),
        // Teste: cada nome de variante aparece uma vez só.
        has_unique_names,
    )(rest)?;
    // Pula espaços e exige o ';' no fim da declaração.
    let (rest, _) = preceded(multispace0, char(';'))(rest)?;
    // Sucesso: o nó AdtDecl (nome copiado para String + a lista de variantes).
    Ok((rest, AdtDecl { name: name.to_string(), variants }))
}
```

Resto da string depois de cada peça bem-sucedida:

```text
entrada:  "type Shape = Circle(int) | Rectangle(int, int);"
depois de type:   " Shape = Circle(int) | Rectangle(int, int);"
depois do nome:   " = Circle(int) | Rectangle(int, int);"
depois do =:      " Circle(int) | Rectangle(int, int);"
depois das vars:  ""
depois do ;:      ""
```

O valor montado é o `AdtDecl` de `Shape` com duas `VariantDecl`.

### `variant` — uma alternativa

Chamada por `adt_decl` depois do `=`. Lê um construtor: `Red` (sem campos) ou `Rectangle(int, int)` (dois `int` posicionais). `Red` é só um nome de exemplo, não uma palavra-chave.

```rust
// Lê um construtor da declaração: Red ou Rectangle(int, int).
pub fn variant(input: &str) -> IResult<&str, VariantDecl> {
    // Pula espaços e lê o nome. Sem filtro de maiúscula (red também passaria).
    let (rest, name) = preceded(multispace0, identifier)(input)?;
    // opt: payload entre () é opcional. Sem '(' (caso Red) → None, não é erro.
    let (rest, fields) = opt(delimited(
        // Abre o payload: '('.
        preceded(multispace0, char('(')),
        // Zero ou mais type_name (int, float, ...) separados por vírgula. Não usa param (sem nome de campo). Circle(int,) falha.
        separated_list0(preceded(multispace0, char(',')), type_name),
        // Fecha o payload: ')'.
        preceded(multispace0, char(')')),
    ))(rest)?;
    // Sucesso: VariantDecl. None (sem parênteses) vira lista vazia — Red e Circle() ficam iguais.
    Ok((rest, VariantDecl {
        // Copia o &str do nome para uma String dona.
        name: name.to_string(),
        // Some(lista) fica a lista; None vira vec![].
        fields: fields.unwrap_or_default(),
    }))
}
```

### O que este arquivo **não** faz

`type_name` ainda só conhece tipos embutidos. `Type::Named` existe na AST, mas daqui não sai esse nó. `type Box = Wrap(Color);` falha: `Color` não é `int`/`float`/…. Aceitar nome de outro ADT no payload seria mudar `type_name`, fora deste commit. Também não verifica se o ADT já foi declarado — isso seria type checker.

## 4. A CLI passa a consumir o arquivo inteiro

`[src/main.rs](../../src/main.rs)`, a única mudança de lógica:

```rust
let unchecked = match all_consuming(program)(&source) {
```

Antes era `program(&source)`, e o `Ok((_, prog))` jogava fora o primeiro elemento da tupla — o trecho **não consumido**.

Fixture real, `[tests/fixtures/invalid_syntax.minic](../../tests/fixtures/invalid_syntax.minic)`:

```text
def foo(
x = 1
```

`fun_decl` não reconhece `def`. `many0` para imediatamente e devolve um programa vazio, com sucesso. O type checker então dizia que faltava `main`. O teste de CLI esperava exatamente isso:

```text
Type error: program must have a main function
```

Com `all_consuming`, o `def foo(...` que sobrou é erro de parse. `[tests/cli/check.test](../../tests/cli/check.test)` passou a esperar `Parse error`. O programa não chega mais ao type checker.

Isso é o caso do guia que a entrega pedia para fechar, e o último exemplo inválido de [docs/12-sintaxe-adt.md](../12-sintaxe-adt.md) seção 5: um `type` sem `;` seguido de mais código não pode ser aceito como programa parcial.

Os testes em `[tests/program.rs](../../tests/program.rs)` já chamavam `all_consuming(program)` e ainda davam `trim()` na fixture. Ou seja, a suíte de parser já era estrita; o buraco estava só na CLI. O `trim` dos testes também escondia o newline final — por isso o `multispace0` do fim de `program` é o que torna a CLI equivalente, sem depender de trim.

## 5. Módulo

`[src/parser/mod.rs](../../src/parser/mod.rs)` ganhou `pub mod types;` e `pub use types::adt_decl;`, no mesmo estilo de `fun_decl`. O parser passa a ter sete arquivos por categoria gramatical, não seis.

## 6. Testes

Não bastou `is_ok()`. Os testes olham a forma da AST, porque um parser pode “aceitar” e montar o nó errado (variante no lugar errado, campo a menos).

`[tests/types_parser.rs](../../tests/types_parser.rs)` chama `variant` e `adt_decl` direto, com `all_consuming`, para o resto da string também ser erro:


| Teste            | Entrada                      | O que trava                  |
| ---------------- | ---------------------------- | ---------------------------- |
| sem payload      | `Red`                        | nome `Red`, `fields` vazio   |
| um campo         | `Circle(int)`                | `[Type::Int]`                |
| dois campos      | `Rectangle(int, int)`        | `[Int, Int]`                 |
| `Color`          | `type Color = Red            | Green                        |
| `Shape`          | `Circle(int)                 | Rectangle(int, int)`         |
| `OptionInt`      | `Some(int)                   | None`                        |
| sem variante     | `type Vazio = ;`             | `is_err` (`separated_list1`) |
| nome repetido    | `type Dup = A                | A(int);`                     |
| vírgula sobrando | `type Shape = Circle(int,);` | `is_err`                     |
| sem `;`          | `type Cor = Vermelho         | Verde`                       |


Integração, em `[tests/program.rs](../../tests/program.rs)` + `[tests/fixtures/adt_types.minic](../../tests/fixtures/adt_types.minic)`: duas declarações de tipo e depois `void main()`. O teste confere `prog.types.len() == 2`, os nomes `Color` e `Shape`, os campos de `Circle` e `Rectangle`, e que a única função é `main`. Isso é o `alt` + a separação nos dois vetores, não o `adt_decl` isolado.

`[tests/parser.rs](../../tests/parser.rs)` ganhou três asserts: `identifier("return")`, `identifier("type")` e `identifier("match")` falham. `return` já estava em `RESERVED` antes; o teste é que não cobria.

## O que não dizer que este commit faz

- Não parseia `match (e) { ... }` nem `Some(42)` como `Expr::Construct`.
- Não recusa `None(1)` nem `Rectangle(1)` como *expressão*: esses exemplos da seção 5 de `docs/12` são uso de construtor, Pessoa 4, e a aridade contra o `VariantDecl` é checagem semântica.
- Não produz `Type::Named`. Payload só com os tipos que `type_name` já conhecia.
- Não mantém `match` de type checker nem de interpretador. Esses nós de declaração nem passam por lá ainda como lógica nova; `Construct`/`Match` continuam no remendo da Pessoa 1 (`"adt/match not yet supported"`). Um arquivo só com `type` e `void main() {}` parseia e segue o pipeline antigo, porque não há expressão nova para o type checker rejeitar.

