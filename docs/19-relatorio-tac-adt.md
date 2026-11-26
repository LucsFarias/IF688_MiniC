# Relatório de alterações — TAC para tipos algébricos e `match`

## 1. Resumo executivo

A terceira entrega leva ADTs e `match` até o gerador de código de três
endereços (TAC). Construtores viram alocação mais escrita da tag e dos campos;
`match` vira uma sequência de testes de tag com um rótulo de falha por braço.
Nenhuma instrução nova foi criada no IR: tudo usa `Param`, `Call`, `Store`,
`Load`, saltos e rótulos que já existiam em [`src/ir/tac.rs`](../src/ir/tac.rs).

O TAC agora é visível pelo CLI:

```bash
cargo run -- --tac tests/fixtures/tac_adt.minic
```

## 2. Decisões e justificativas

| Decisão | Justificativa e efeito |
|---|---|
| Objeto ADT = bloco de palavras de 8 bytes; tag no deslocamento 0, campo `i` em `8 * (i + 1)` | Segue a convenção `i * 8` já usada no comentário de [`tac.rs`](../src/ir/tac.rs). A tag é o índice da variante na declaração (`Circle` = 0, `Rectangle` = 1). |
| Alocação por `param size` + `t := call @alloc, 1` | Reaproveita `Call` em vez de criar uma instrução `Alloc`. `@` não pode iniciar identificador MiniC, então `@alloc` nunca colide com função do usuário. |
| Variantes sem payload também são alocadas (8 bytes, só a tag) | Representação uniforme: o `match` sempre lê a tag em `a[0]`. Custo assumido: uma alocação para `None`/`Nil`; tag imediata seria a otimização seguinte. |
| Tabela de variantes no `Environment` do codegen | `Environment::with_types(&program.types)` mapeia variante → `(tag, tipos dos campos)`. Os tipos dos campos dão o tipo dos endereços carregados. `Environment::new()` continua existindo, com tabela vazia. |
| Scrutinee avaliado uma vez | Igual ao interpretador: `match (f(x))` chama `f` uma vez só. |
| Testes do padrão antes dos bindings | Um braço que falha no meio de um padrão aninhado não escreve em variável nenhuma. |
| Bindings viram variáveis comuns do TAC | Seguro porque o checker proíbe sombreamento: o binding nunca sobrescreve uma variável visível. |
| Último rótulo de falha cai em `L_end` | O checker garante exaustividade; não há caminho válido que chegue ali. |

## 3. Regras de tradução

### 3.1 Construtor

\[
trExpr(V(e_1, \dots, e_n)) \Rightarrow (t,\ I_1 \mathbin{+\!\!+} \dots \mathbin{+\!\!+} I_n \mathbin{+\!\!+} [\texttt{param } 8(n+1),\ t := \texttt{call @alloc, 1},\ t[0] := tag(V),\ t[8] := a_1, \dots])
\]

`Shape s = Circle(3);`

```text
param 16
temp1 := call @alloc, 1
temp1[0] := 0
temp1[8] := 3
s := temp1
```

Argumentos aninhados são avaliados antes da alocação externa, da esquerda
para a direita.

### 3.2 `match`

```text
(a, I) = trExpr(scrutinee)          -- uma vez
L_end fresh
para cada braço p => { B }:
    L_next fresh
    testes(p, a, L_next)
    bindings(p, a)
    trStmt(B)
    goto L_end
    L_next:
L_end:
```

Padrão `p` contra o endereço `a`, com rótulo de falha `Lf`:

| Padrão | Testes | Bindings |
|---|---|---|
| `_` | nenhum | nenhum |
| `x` | nenhum | `x := a` |
| `V(p1..pn)` | `t := a[0]`, `if t != tag(V) goto Lf`; para cada subpadrão variante: `ti := a[off]` e recursão em `ti` | subpadrão `x` no campo `i`: `x := a[8(i+1)]` |

Exemplo (`area`):

```text
area:
  temp1 := s[0]
  if temp1 != 0 goto Label2
  r := s[8]
  temp2 := r + r
  return temp2
  goto Label1
Label2:
  temp3 := s[0]
  if temp3 != 1 goto Label3
  w := s[8]
  h := s[16]
  temp4 := w + h
  return temp4
  goto Label1
Label3:
Label1:
  return 0
```

Padrão aninhado `Cons(_, Cons(x, _))`: o mesmo `Lf` vale nos dois níveis.

```text
  temp5 := l[0]
  if temp5 != 0 goto Label5
  temp6 := l[16]
  temp7 := temp6[0]
  if temp7 != 0 goto Label5
  x := temp6[8]
```

O `return` dentro do braço não precisa de nada especial: vira `return a` no
meio da sequência, igual a um `return` dentro de `if`.

## 4. Ajustes no gerador base

Necessários para que programas com ADT possam ser traduzidos:

- **Todas as funções**: `translate_program` (agora `pub`) traduz cada função
  na ordem do arquivo, cada uma começando pelo rótulo com o seu nome. Antes,
  só a `main` era traduzida.
- **`Decl`**: `T x = e` vira `trExpr(e)` seguido de `x := a`, como atribuição.
- **`Return`**: `return e` vira `trExpr(e)` + `return a`; `return;` vira `return`.
- **`trCond` conforme [`tac_rules.tex`](tac_rules.tex)**: um único rótulo de
  falso, com queda no caminho verdadeiro. Relacionais usam o operador negado
  (`x < y` → `if x >= y goto Lf`); identificador usa `if_false x goto Lf`;
  `&&` concatena; `!` de relacional usa o operador original. O `if/else` passa
  a usar `L_else` e `L_end`, e o teste do professor
  `test_if_else_with_relational_condition` passou a passar.
  - Diferença consciente dos slides: `a || b` usa `trCond` nos dois lados
    (`trCond(a, L_right); goto L_true; L_right: trCond(b, Lf); L_true:`).
    A regra dos slides usa `trExpr(a)`, que falharia para `x < y || c`,
    porque relacional como valor não é suportado.
- **`Display`** para `Address`, `Operator` e `Instruction`, na notação dos
  slides (`t := a + b`, `if_false a goto L`, `x[i] := y`, `t := call f, n`).
- **Flag `--tac`** em [`src/main.rs`](../src/main.rs).

## 5. Testes

Em [`tests/tac_gen.rs`](../tests/tac_gen.rs), comparando a sequência exata:

- teste do professor (`if/else` com relacional);
- construtor com payload (instruções e tipos dos endereços);
- construtor sem payload;
- `match` simples com bindings e `return` nos braços;
- padrão aninhado com o mesmo rótulo de falha;
- braço com binding do valor inteiro (`other := o`, sem teste);
- todas as funções traduzidas, na ordem do arquivo;
- `Display` das instruções.

CLI: [`tests/cli/tac.test`](../tests/cli/tac.test) com a fixture
[`tests/fixtures/tac_adt.minic`](../tests/fixtures/tac_adt.minic).

`cargo test` completo passa.

## 6. Limitações

Continuam com `todo!()` no gerador, por serem partes do MiniC base fora do
escopo do projeto: `while`, `if` sem `else`, `-`, `*`, `/`, negação, chamada
como expressão, relacionais como valor, arrays e atribuição a índice. Por
isso `codigos_rapidos/adt_match.minic` (que usa `*` e chamadas dentro de
expressões) ainda não é traduzido por inteiro; a demonstração usa
`tests/fixtures/tac_adt.minic`.

Também não fazem parte desta entrega: interpretador de TAC, implementação
de `@alloc` e geração para RISC-V/LLVM.
