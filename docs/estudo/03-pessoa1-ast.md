# Pessoa 1 — a AST passa a poder representar ADT

Commit: `be73b1b` (“feat(ast) : add ADT and patter-matching types to the AST”), autor Eduardo.

Este commit **não lê** `type` nem `match`. Nenhum `.minic` novo passa a ser aceito. O que ele faz é alargar os tipos em `[src/ir/ast.rs](../../src/ir/ast.rs)` para a forma combinada em [docs/12-sintaxe-adt.md](../12-sintaxe-adt.md), seção 3. As Pessoas 2, 3 e 4 só constroem esses nós; quem os definiu foi aqui.

A AST **antes** deste commit é a do snapshot `c15ae02`, detalhada em [02-minic-base.md](02-minic-base.md). Abaixo, o recorte que importa para ver o que faltava.

## Como a AST se comportava antes

O programa MiniC era só uma lista de funções. Não existia declaração de tipo no topo do arquivo. `Program` tinha um único campo:

```rust
pub struct Program<Ty> {
    pub functions: Vec<FunDecl<Ty>>,
}
```

Um arquivo como este:

```c
int add(int x, int y) {
  return x + y;
}

void main() {
  int n = add(1, 2);
  print(n);
}
```

virava uma árvore assim:

```text
Program
  functions:
    FunDecl { name: "add",  params: [("x", Int), ("y", Int)], return_type: Int,  body: return x + y }
    FunDecl { name: "main", params: [],                       return_type: Unit, body: { Decl n = Call add; Call print } }
```

Não havia um segundo vetor. Nada equivalente a `type Shape = ...` tinha onde ser pendurado. O parser do topo era `many0(fun_decl)`: o combinador `many0` aplica uma regra **zero ou mais vezes**, junta os resultados numa lista e para na primeira tentativa que falha (sem tornar isso um erro do programa inteiro). `fun_decl` é a regra de uma função (`int add(...) { ... }`). Juntos, “repita função até não conseguir mais”. Se o arquivo começasse com `type`, `fun_decl` falhava na hora, `many0` devolveva lista vazia (ou o prefixo de funções já lidas) e o resto do texto ficava para trás.

Os tipos MiniC eram só os embutidos:

```text
Type = Unit | Int | Float | Bool | Str | Array(Type) | Fun(...) | Any
```

`int x` era `Type::Int`. `void` era `Type::Unit`. `print` usava `Type::Any` na stdlib. Não existia `Type::Named`: não havia como escrever, na árvore, “o parâmetro `s` tem tipo `Shape`”. `Shape` nem era um tipo conhecido.

`Type` descreve que espécie de coisa algo é. `Literal` é um valor escrito no código.

As expressões (`Expr`) eram literal, identificador, aritmética, comparação, `and`/`or`/`!`, chamada de função (`Call`), array e índice. `add(1, 2)` era `Expr::Call`. Não existia construtor de variante nem `match`. `Circle(3)` não tinha nó próprio — no parser antigo, se passasse, seria a mesma forma de uma **chamada de função** chamada `Circle`.

Não existia `Pattern`, `MatchArm`, `AdtDecl` nem `VariantDecl`. O lado esquerdo de um `=>` simplesmente não fazia parte da linguagem.

A decoração `Ty` já funcionava como hoje: o parser gera `Program<()>` (AST não tipada); o type checker devolve `Program<Type>` (cada expressão ganha `Int`, `Bool`, etc.). O que mudou neste commit não é esse esquema. É o conjunto de **formas** que a árvore sabe representar.

Por isso o programa-alvo da entrega 1 era irrepresentável:

```c
type Shape = Circle(int) | Rectangle(int, int);

int area(Shape s) {
  return match (s) { Circle(r) => r * r; Rectangle(w, h) => w * h; };
}
```

Faltavam: um lugar para a linha `type`, um `Type` para `Shape`, um nó para `match`, um nó para o padrão `Circle(r)`, e um nó para construir `Circle(...)` como valor (não como `Call`). O resto desta página é exatamente esses nós.

A sintaxe que esses nós representam é a do exemplo acima.

## O que entrou em `ast.rs`

Antes, a AST só tinha funções, tipos embutidos e expressões como `1 + 2` / `add(1, 2)`. Para o MiniC aceitar o programa de `Shape`, a árvore precisa de **três coisas diferentes**, que a Pessoa 1 modelou em tipos separados.

Pense nelas como três papéis:


| Papel no fonte                   | O que faz                              | Tipo na AST               |
| -------------------------------- | -------------------------------------- | ------------------------- |
| `type Shape = Circle(int) | ...` | **declara** um tipo novo               | `AdtDecl` + `VariantDecl` |
| `Circle(3)`                      | **constrói** um valor                  | `Expr::Construct`         |
| `Circle(r)` num `match`          | **testa e nomeia** pedaços de um valor | `Pattern`                 |


Não é o mesmo nó. `Circle(int)` na declaração é um tipo de campo. `Circle(3)` numa expressão é um valor. `Circle(r)` num `match` não calcula nada: pergunta “isto é um Circle?” e, se for, chama o raio de `r`.

### 1. Nomear o tipo: `Type::Named`

O parâmetro `Shape s` precisa de um tipo MiniC. `int` já era `Type::Int`. `Shape` não existia. A variante nova é só “um tipo cujo nome é esta string”:

```rust
Named(String),   // "Shape", "Color", "OptionInt"
```

Aqui `String` é o tipo **de Rust**: a variante `Named` carrega um texto (o nome que o programador escreveu no `.minic`). Não é uma declaração MiniC, e não é o `str` da linguagem-objeto (`Type::Str`).

`Type::Named("Shape")` também **não** é a definição do ADT. É só o **uso** do nome, igual `int` numa assinatura.


| Onde                                       | O que é                                      |
| ------------------------------------------ | -------------------------------------------- |
| `type Shape = Circle(int) | ...;` no MiniC | definição → `AdtDecl { name: "Shape", ... }` |
| `Shape s` no MiniC                         | menção ao nome → `Type::Named("Shape")`      |
| `Named(String)` no Rust da AST             | o campo que guarda esse nome como texto      |


Se o MiniC tivesse `type String = ...`, isso seria um ADT cujo **nome MiniC** é `String` (`AdtDecl { name: "String", ... }`). Ao usar esse tipo, `Type::Named("String")`. O `String` de Rust (tipo em que o compilador está escrito) não tem relação com isso.

### 2. Definir o ADT: `AdtDecl` e `VariantDecl`

```c
type Shape = Circle(int) | Rectangle(int, int);
```

vira um `AdtDecl`:

```text
AdtDecl {
  name: "Shape",
  variants: [
    VariantDecl { name: "Circle",    fields: [Int] },
    VariantDecl { name: "Rectangle", fields: [Int, Int] },
  ]
}
```

`fields` é uma lista de tipos **na ordem dos parênteses**, sem nomes de campo. Não existe `radius: int`; existe “o primeiro campo é `int`”. Por isso o payload é chamado posicional.

Esses dois structs **não** têm o parâmetro `Ty`. `Ty` é a decoração que o type checker cola em expressões (`()` depois do parse, `Type` depois da checagem). Uma declaração `type ...` não é uma expressão: ela não tem um “tipo do resultado”. Por isso fica fora desse esquema.

O programa inteiro passou a guardar essas definições num vetor próprio:

```rust
pub struct Program<Ty> {
    pub types: Vec<AdtDecl>,           // as linhas `type ...;`
    pub functions: Vec<FunDecl<Ty>>,   // como antes
}
```

O exemplo acima: `program.types[0]` é o `Shape`; `program.functions` tem `area`.

### 3. Construir um valor: `Expr::Construct`

Quando o código **usa** o construtor como expressão (`Circle(3)`, `Red`), isso é um `Expr`, porque produz um valor. A variante nova:

```rust
Construct { name: String, args: Vec<ExprD<Ty>> }
```

`Circle(3)` → nome `"Circle"`, `args` com o literal `3`. `Red` (sem payload) → nome `"Red"`, `args` vazio.

`Expr::Call` continua existindo para funções (`print(42)`, `area(s)`). Os dois nós se parecem no texto (`Nome(...)`). Quem separa construtor de chamada **não é este commit**: é o parser da Pessoa 4, pela primeira letra maiúscula. Aqui só existem os dois lugares na árvore.

### 4. Descrever uma forma: `Pattern` (não é `Expr`)

O lado esquerdo de `=>` não soma, não chama função, não constrói valor. Ele só diz “se o valor tiver esta forma, ligue estes nomes”. Por isso `Pattern` é um enum à parte, sem `Ty`:

```rust
pub enum Pattern {
    Wildcard,                                          // _
    Bind(String),                                      // r
    Variant { name: String, fields: Vec<Pattern> },    // Circle(r), Red
}
```

No exemplo:


| Texto             | `Pattern`                                                       |
| ----------------- | --------------------------------------------------------------- |
| `Circle(r)`       | `Variant { name: "Circle", fields: [Bind("r")] }`               |
| `Rectangle(w, h)` | `Variant { name: "Rectangle", fields: [Bind("w"), Bind("h")] }` |
| `_`               | `Wildcard`                                                      |


O tipo de `r` **não** é inferido olhando o padrão. O type checker (entrega futura) olha o `VariantDecl` de `Circle`, vê que o primeiro campo é `int`, e atribui `int` ao nome `r`. O padrão só aponta o buraco.

Se `Pattern` fosse `Expr`, a AST aceitaria `Circle(1 + 1)` como padrão. A gramática da entrega 1 proíbe isso: dentro do padrão só entra outro padrão, nunca uma expressão. Separar os tipos faz essa combinação ser impossível de representar, em vez de ser um erro tarde, no type checker ou no interpretador.

### 5. O `match` como expressão: `Expr::Match` e `MatchArm`

```c
match (s) {
  Circle(r) => r * r;
  Rectangle(w, h) => w * h;
}
```

é um `Expr::Match`:

```text
Match {
  scrutinee: Ident("s"),          // o valor que está sendo examinado
  arms: [
    MatchArm { pattern: Circle(r),     body: r * r },
    MatchArm { pattern: Rectangle(w,h), body: w * h },
  ]
}
```

`MatchArm<Ty>` é só esse par: padrão (sem `Ty`) + corpo (expressão de verdade, com `Ty`, porque `r * r` calcula um `int`).

`scrutinee` é o nome da literatura de compiladores para “a expressão que o `match` observa”. Aqui, `s`.

```mermaid
flowchart TD
    prog["Program"]
    prog --> types["types: Vec de AdtDecl"]
    prog --> funs["functions: Vec de FunDecl"]
    types --> shape["AdtDecl Shape"]
    shape --> circle["VariantDecl Circle campos Int"]
    shape --> rect["VariantDecl Rectangle campos Int Int"]
    funs --> area["FunDecl area"]
    area --> m["Expr Match"]
    m --> scrut["scrutinee: s"]
    m --> arm1["MatchArm Circle r => r * r"]
    m --> arm2["MatchArm Rectangle w h => w * h"]
```





## Por que o resto do commit existe

`match` em Rust é exaustivo. Colocar `Construct` e `Match` em `Expr`, e `types` em `Program`, quebra todo lugar que montava `Program { functions }` ou que listava as variantes de `Expr` sem um `_`.

Os outros arquivos do commit são **remendo para o** `cargo build` **continuar verde**. Não há análise nem execução de ADT neles:

- `src/parser/program.rs` — o `Program { functions }` antigo passa a `Program { types: Vec::new(), functions }`. Lista de tipos sempre vazia. A Pessoa 2 substitui essa função.
- `src/semantic/type_checker.rs` — repassa `program.types` para o `Program` de saída, e os `match` em `Expr` ganham braços que devolvem erro `"adt/match not yet supported"`.
- `src/interpreter/eval_expr.rs` — o mesmo erro, como `RuntimeError`.

`src/codegen/tac_code_gen.rs` não foi editado. Os `match` de lá já terminam em `_ => todo!()`, então as variantes novas caem no coringa.

O commit também adiciona [docs/12-sintaxe-adt.md](../12-sintaxe-adt.md) e [docs/13-plano-trabalho-adt.md](../13-plano-trabalho-adt.md). São a gramática fechada e a divisão do trabalho, não código.

## O que dizer na apresentação

A Pessoa 1 entregou o contrato. Depois desse commit o projeto ainda só parseia funções, mas a árvore já tem onde pendurar declaração de tipo, construtor, padrão e `match`. Quem compila `type` e `match` são os commits seguintes; quem checa tipo e quem executa ainda recusa esses nós de propósito.