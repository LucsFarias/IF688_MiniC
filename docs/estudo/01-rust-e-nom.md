# Rust e nom — o mínimo para ler este repositório

Este texto não ensina Rust. Só cobre o que aparece de fato no parser e na AST do MiniC, comparado com C, Java e Haskell.

## `enum` aqui não é o enum de C

Em C, `enum` é um inteiro com nomes. Em Rust (e em Haskell, `data`), `enum` é um **tipo soma**: cada variante pode carregar dados diferentes.

```rust
pub enum Type {
    Int,                          // sem dado, como um construtor nulo
    Array(Box<Type>),             // carrega outro Type
    Named(String),                // carrega um nome
}
```

O equivalente em Haskell seria `data Type = Int | Array Type | Named String`.

`match` em cima de um `enum` é **exaustivo**: se você acrescenta uma variante e esquece um braço, o compilador recusa o programa. É por isso que a Pessoa 1, ao adicionar `Expr::Construct` e `Expr::Match`, precisou tocar em todo `match` sobre `Expr` que não tinha um `_` no final.

## `Box<T>`

Em C, um struct pode ter um campo `struct Node *left`. O campo não guarda o nó inteiro: guarda um ponteiro, cujo tamanho é sempre o mesmo (8 bytes numa máquina 64-bit). Em Java, todo objeto já é uma referência; você nem pensa nisso.

Rust, por padrão, **embute** o valor no lugar. Se `Expr` tivesse um campo `Expr` direto, o compilador perguntaria: “qual é o tamanho de `Expr`?” A resposta dependeria de outro `Expr` dentro, que dependeria de outro, ad infinitum. O tipo não teria tamanho finito, e o compilador recusa.

`Box<T>` é o ponteiro com dono. `Box<Expr>` tem tamanho fixo (o tamanho de um ponteiro). O `Expr` apontado mora no heap. Quem tem a `Box` é responsável por liberar essa memória — o compilador faz isso no fim da vida do valor, sem `free` manual.

Na AST do MiniC isso aparece o tempo todo, porque expressões e tipos são recursivos:

```rust
pub enum Expr<Ty> {
    Add(Box<ExprD<Ty>>, Box<ExprD<Ty>>),  // 1 + 2: dois filhos, cada um numa Box
    Neg(Box<ExprD<Ty>>),                  // -x
    // ...
}

pub enum Type {
    Array(Box<Type>),                     // int[] é um Type que contém outro Type
    // ...
}
```

`1 + 2` vira um `Add` com duas `Box`: a da esquerda aponta para o literal `1`, a da direita para o literal `2`. Sem `Box`, essa árvore não compilava.

`Box` não é um array nem uma lista. É **um** valor indireto. Lista de filhos é `Vec<T>`.

## `Vec<T>` e `Option<T>`

- `Vec<T>` é um array dinâmico (`std::vector` / `ArrayList`).
- `Option<T>` é um valor que pode existir ou não. É um `enum` com dois casos: `Some(x)`, quando há um `T`, e `None`, quando não há. Em Java isso é o papel de `Optional`; em Python, de um valor ou `None`. A diferença é que o tipo obriga o código a tratar os dois casos — não dá para usar `x` esquecendo que ele pode faltar. No parser, `opt(p)` tenta a regra `p`: se casar, devolve `Some(valor)`; se não casar, devolve `None` e **não** é erro. A regra de fora segue em frente. É assim que `Red` (sem parênteses) e `Rectangle(int, int)` passam pela mesma função: o payload é opcional.

## `String` e `&str`

`String` é dona do texto (heap, pode crescer). `&str` é uma fatia emprestada de um texto que já existe — no parser, quase sempre uma fatia da string de entrada. Por isso `identifier` devolve `&str`, e quem guarda o nome na AST chama `.to_string()` para copiar.

## O `?`

Esta linha aparece o tempo todo no parser. Ela faz três coisas, da direita para a esquerda:

```rust
let (rest, name) = preceded(...)(input)?;
```

1. `preceded(...)` monta um parser. `(input)` chama esse parser na string que ainda falta ler. A chamada devolve um `Result`: ou `Ok((resto, valor))`, ou `Err(...)`.
2. O `?` no fim olha esse `Result`. Se for `Err`, a função **atual** para e devolve esse mesmo erro para quem a chamou — o resto da função não roda. Se for `Ok`, o `?` tira o valor de dentro e a função segue.
3. O `let (rest, name) = ...` só roda no caso de sucesso. O valor dentro do `Ok` é um par: o que sobrou da string (`rest`) e o que foi reconhecido (`name`). O `let` dá nome a cada metade.

Sem o `?`, a mesma linha seria um `match`:

```rust
let (rest, name) = match preceded(...)(input) {
    Ok(pair) => pair,
    Err(e) => return Err(e),
};
```

O `?` é só essa forma curta. Cada linha com `?` é “parseia isto; se falhar, desisto daqui”.

## Genéricos: `Program<Ty>`

A AST é a mesma árvore em duas fases. O parâmetro `Ty` é o que cada nó “sabe” sobre o próprio tipo:

| Fase | `Ty` | Significado |
|---|---|---|
| Saída do parser | `()` | tupla vazia; o parser não calculou tipo nenhum |
| Saída do type checker | `Type` | cada nó carrega `Int`, `Bool`, etc. |

`UncheckedProgram` é só um apelido de `Program<()>`. `CheckedProgram` é `Program<Type>`. Uma definição só, dois usos. O campo é `ty: Ty` dentro de `ExprD<Ty>`: a forma da expressão (`exp`) fica separada da decoração (`ty`).

## nom: parser combinator, não um lexer à parte

`nom` não gera um analisador a partir de uma gramática. Você escreve funções pequenas e as compõe. Cada parser tem o tipo:

```text
fn(input: &str) -> IResult<&str, T>
```

`IResult<&str, T>` é o tipo de retorno do `nom`. Por baixo, é um `Result` com dois casos:

| Caso | Forma | Significado |
|---|---|---|
| sucesso | `Ok((resto, valor))` | a regra casou |
| falha | `Err(...)` | a regra não casou |

O `T` é o que a regra constrói (`VariantDecl`, `&str`, `Type`, …). O `&str` do `IResult` **não** é a entrada original: no sucesso, é o que **ainda falta ler**.

Exemplo. A entrada é `"Red | Green"` e a regra é `identifier`. O identificador consome `Red`. O retorno é:

```text
Ok((" | Green", "Red"))
```

- `"Red"` — o valor reconhecido.
- `" | Green"` — o resto. O próximo parser começa daí, não do início da string.

Por isso as funções do parser encadeiam `rest`: cada linha recebe o que a anterior deixou.

```rust
let (rest, name) = identifier(input)?;   // name = "Red", rest = " | Green"
let (rest, _)    = char('|')(rest)?;     // agora rest = " Green"
```

O primeiro elemento do `Ok` **não é o texto lido**. Se você ignorar o resto, um arquivo pela metade parece um parse completo. É o bug que a Pessoa 2 corrige com `all_consuming`: esse combinador exige que o resto final seja a string vazia.

Combinadores que aparecem neste código:

| Combinador | O que faz |
|---|---|
| `tag("type")` / `char(';')` | casa um texto ou um caractere exato |
| `multispace0` / `multispace1` | zero ou mais / um ou mais espaços, tabs, newlines |
| `preceded(a, b)` | casa `a` depois `b`, devolve só `b` |
| `terminated(a, b)` | casa `a` depois `b`, devolve só `a` |
| `delimited(abre, miolo, fecha)` | casa os três, devolve o miolo |
| `alt((p, q))` | tenta `p`; se falhar sem consumir de um jeito irreparável, tenta `q`. Ordem importa |
| `opt(p)` | `p` ou nada → `Option` |
| `map(p, f)` | roda `p` e transforma o valor com `f` |
| `many0(p)` | zero ou mais `p`, numa `Vec`. Para quando `p` falha |
| `separated_list0(sep, p)` | `p (sep p)*`, pode ser vazia |
| `separated_list1(sep, p)` | igual, mas exige pelo menos um `p` |
| `verify(p, pred)` | roda `p` e falha se `pred` devolver `false` |
| `all_consuming(p)` | `p` precisa consumir a string inteira; sobra vira erro |

Dois hábitos do código que valem para qualquer arquivo do parser:

1. Quase toda regra começa com `preceded(multispace0, ...)` porque não há fase léxica separada jogando fora o espaço.
2. `alt` é guloso da esquerda para a direita e para no primeiro sucesso. Se duas regras compartilham prefixo, a mais longa tem que vir primeiro (é o motivo de `int[][]` aparecer antes de `int[]` em `type_name`).
