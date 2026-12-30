# Toco Client: briefing de design

Para quem vai desenhar a marca, o mascote, o launcher e as telas dentro do jogo.

## 1. O produto

O Toco Client é um client de PvP para Minecraft Java. Ele tem duas partes:

- **Launcher:** app de computador onde o jogador entra na conta, escolhe a versão e clica em Jogar.
- **Mod:** o que aparece dentro do jogo, como HUD, menu de mods e player de música.

**Diferencial:** o Synthonize vem embutido. O jogador ouve música, troca de faixa e vê a letra sem sair da partida.

**Público:** jogadores de PvP, principalmente brasileiros, muitos em PC fraco. Eles conhecem Lunar, Badlion e Feather e trocam de client por FPS, visual e facilidade.

**A sensação certa:** rápido, limpo e com personalidade. O tucano traz o humor; a interface fica séria e sai da frente.

| É | Não é |
|---|---|
| Direto | Cheio de painéis e banners |
| Escuro com um ponto de laranja | Neon gamer com brilho em tudo |
| Brasileiro no mascote e no tom | Caricatura tropical com palmeiras |
| Marca própria | Cópia do visual do Minecraft |

---

## 2. Marca

### Logo

- **Símbolo:** cabeça do tucano de perfil, olhando para a direita. O bico ocupa mais da metade da largura.
- **Teste principal:** reconhecível em 16 × 16 px e em uma cor só.
- **Construção:** formas geométricas, cantos levemente arredondados, sem contorno fino.
- **Nome:** "Toco" em destaque. "Client" menor, ou ausente quando o símbolo estiver junto.

**Versões:** horizontal, vertical, só símbolo, monocromática clara e monocromática escura.

### Cores

Saem do próprio tucano-toco: plumagem preta, peito claro, bico laranja e pele azul em volta do olho.

| Token | Hex | Uso | Contraste sobre `bg` |
|---|---|---|---|
| `bg` | `#0E1116` | Fundo | |
| `surface` | `#171B22` | Cards, painéis, barra lateral | |
| `border` | `#2A303A` | Divisórias (só decorativa) | |
| `text` | `#F5F3EE` | Texto principal | 17,1 |
| `text-muted` | `#9AA3B0` | Texto secundário | 7,4 |
| `primary` | `#FF8A1F` | Jogar, mod ligado, item ativo | 8,0 |
| `accent` | `#3DB8FF` | Música, links, foco do teclado | 8,6 |
| `success` | `#4ADE80` | Online, concluído | 10,9 |
| `danger` | `#FF5C5C` | Erro, remover | 6,2 |

**Regras de cor**

- Texto sobre laranja é sempre `#0E1116`. Branco sobre laranja dá só 2,4 de contraste e reprova.
- Laranja é ação. Azul é música. Não troque os papéis.
- Só um botão laranja preenchido por tela.
- Nunca indique estado só pela cor: use também ícone, texto ou posição.

### Tipografia

| Uso | Fonte | Tamanho |
|---|---|---|
| Títulos | Sora SemiBold | 28 / 20 |
| Interface | Inter Regular e Medium | 14 / 13 |
| Números do HUD, FPS, tempo | JetBrains Mono | 13 |

São fontes abertas, mas confirme a licença na hora de embutir. Mínimo de 12 px no launcher.

### Espaço e forma

- Espaçamento em múltiplos de 4: 4, 8, 12, 16, 24, 32
- Raio: 6 em botões e campos, 10 em cards, 14 em janelas
- Separação por cor de superfície, não por sombra
- Ícones de traço, 20 px, espessura 1,75

---

## 3. Mascote: Toco

### Personalidade

Confiante, rápido e meio debochado. Provoca, mas não humilha. É o amigo que joga bem e ainda escolhe a música.

### Aparência

- Tucano-toco estilizado: corpo preto, peito claro, bico laranja com ponta preta, anel azul no olho
- Cabeça grande e corpo pequeno, com cerca de duas cabeças de altura
- Bico com 60% da largura da cabeça
- Olhar semicerrado e confiante, com sobrancelha marcada
- Acessório fixo: **headphone** azul, que representa o Synthonize
- Forma simples, sem textura de pena

### O que evitar

- **Outros tucanos famosos**, em especial mascotes de cereal: nada de bico listrado em várias cores ou corpo azul
- Estilo de bloco ou pixel que pareça personagem do Minecraft
- Espadas, blocos ou itens copiados do jogo
- Sangue ou arma realista

### Poses para entregar

| Pose | Onde aparece |
|---|---|
| Neutra, de braços cruzados | Site, tela de login |
| Ouvindo música, de olhos fechados | Player, tela de conectar o Synthonize |
| Correndo | Baixando, atualizando |
| Comemorando | Primeira abertura concluída |
| Confuso, de cabeça inclinada | Erro, sem internet |
| Dormindo | Lista vazia |
| Só a cabeça | Ícone, bandeja do sistema, Discord |

### Prompt para gerar conceitos

```
Original mascot character: a confident toco toucan with a black body, cream chest,
oversized solid orange beak with a black tip, bright blue ring around the eye,
wearing blue over-ear headphones. Big head, small body, arms crossed, half-lidded smirk.
Flat vector style, bold geometric shapes, no outlines, no feather texture,
limited palette: #0E1116, #F5F3EE, #FF8A1F, #3DB8FF. Plain background, full body, front three-quarter view.
No text, no weapons, no pixel art, no striped or rainbow beak.
```

Use a imagem gerada como referência e redesenhe a versão final em vetor. Só assim ela fica igual em todas as poses e nítida em 16 px.

---

## 4. Launcher

**Janela:** 1120 × 700, mínimo de 960 × 600. Barra de título própria com minimizar, maximizar e fechar.

### Estrutura fixa

```
┌──────┬───────────────────────────────────────────────┐
│ Logo │  Título da tela                    Conta  ─ □ ×│
├──────┼───────────────────────────────────────────────┤
│ Início│                                              │
│ Mods  │                                              │
│ Música│                 Conteúdo                     │
│ Perfis│                                              │
│       │                                              │
│ Ajustes                                              │
├──────┴───────────────────────────────────────────────┤
│ ▣ Faixa · Artista      ⏮ ⏯ ⏭   ───●─────   🔊       │
└──────────────────────────────────────────────────────┘
```

- Barra lateral de 200 px, com ícone e texto. Vira 64 px só com ícones abaixo de 1040 px.
- Barra de música de 64 px. Some por completo se o Synthonize não estiver conectado.

### 4.1 Login

**Objetivo:** entrar com a conta Microsoft.

- Mascote neutro à esquerda, ação à direita
- Título: "Bora jogar"
- Texto: "Entre com a conta Microsoft que tem o Minecraft Java."
- Botão: "Entrar com a Microsoft"
- Rodapé: aviso de produto não oficial (seção 7)

**Estados:** padrão, aguardando o navegador, conta sem o jogo, conta infantil sem família, sem internet.

### 4.2 Início

**Objetivo:** jogar em um clique. É a tela mais importante.

```
┌──────────────────────────────────────────────┐
│                                   (mascote)  │
│  Olá, NomeDoJogador                          │
│                                              │
│  [        JOGAR        ]  [ 26.4.1 ▾ ]       │
│  Perfil PvP · 12 mods ligados                │
│                                              │
├──────────────────────┬───────────────────────┤
│ Servidores recentes  │ Novidades             │
│ nome · ping · [Entrar]│ título · data        │
└──────────────────────┴───────────────────────┘
```

- Botão Jogar com 56 px de altura, o único laranja da tela
- Seletor de versão colado ao botão
- No máximo 3 servidores e 2 novidades

**Estados do botão**

| Estado | Texto | Visual |
|---|---|---|
| Pronto | Jogar | Laranja preenchido |
| Baixando | Baixando 42% | O laranja preenche o botão conforme avança |
| Abrindo | Abrindo o jogo | Desativado, com indicador |
| Rodando | Jogando | Contorno laranja; ao lado, "Fechar jogo" |
| Falhou | Tentar de novo | Mensagem abaixo com o motivo |

### 4.3 Mods

**Objetivo:** achar, ligar e ajustar um mod em segundos.

```
┌──────────────────────────────────────────────┐
│ [ Buscar mod            ]   Perfil: PvP ▾    │
│ Todos  HUD  Combate  Visual  Desempenho      │
├─────────────┬─────────────┬──────────────────┤
│ ícone    ◉  │ ícone    ○  │  FPS             │
│ FPS         │ CPS         │  Prévia ao vivo  │
│ Ajustar     │ Ajustar     │  Cor, tamanho... │
└─────────────┴─────────────┴──────────────────┘
```

- Grade de cards de 3 colunas; abrir um mod mostra o painel de ajustes à direita
- **Card:** ícone, nome, descrição de uma linha, chave de liga e desliga
- Clicar na chave só liga ou desliga. Clicar no resto abre os ajustes.
- Mod ligado: chave laranja à direita e texto "Ligado"
- **Selo "Confira o servidor":** para mods que alguns servidores proíbem, como freelook e minimapa. Usa ícone e texto.

**Painel de ajustes:** prévia do mod no topo, controles embaixo e "Restaurar padrão" no fim.

**Estados:** carregando, busca sem resultado, mod incompatível com a versão, mod bloqueado no servidor atual.

### 4.4 Música

**Objetivo:** conectar o Synthonize e escolher o que tocar.

- **Desconectado:** mascote ouvindo música, "Sua música dentro do jogo" e o botão "Conectar Synthonize"
- **Conectado:** busca, playlists em grade, fila e letra ao vivo
- **Ajustes rápidos:** teclas de atalho, mostrar no HUD, baixar o volume em combate

Todos os destaques desta tela são azuis.

> O Synthonize ainda não tem API. Desenhe a tela completa, mas a primeira versão pública pode sair com ela escondida.

### 4.5 Perfis

- Lista de perfis com nome, versão, número de mods e último uso
- Ações: jogar, duplicar, renomear, exportar, excluir
- Excluir pede confirmação com o nome do perfil

### 4.6 Ajustes

| Grupo | Itens |
|---|---|
| Jogo | RAM com valor sugerido, resolução, pasta |
| Launcher | Idioma, abrir com o sistema, ao jogar: manter ou minimizar |
| Discord | Mostrar atividade, mostrar música, mostrar servidor (**desligado**), vincular conta |
| Contas | Trocar, adicionar, remover |
| Sobre | Versão, licenças, contato, aviso de não oficial |

### 4.7 Primeira abertura

Três passos, com opção de pular os dois últimos:

1. Entrar com a Microsoft
2. Escolher um kit de mods: **Leve**, **PvP** ou **Completo**
3. Conectar Discord e Synthonize

Termina no Início, com o botão Jogar pronto.

---

## 5. Dentro do jogo

O jogador está em combate. Tudo aqui precisa ser lido em um relance e custar pouco FPS.

### 5.1 HUD

- Fundo `#0E1116` a 60%, raio 4, texto `#F5F3EE`
- Sem animação contínua e sem desfoque
- Centro da tela livre: nada além da mira
- Cada item pode ser movido, redimensionado de 50% a 200% e ficar sem fundo

**Desenhar:** FPS, CPS, ping, keystrokes, coordenadas, armadura, efeitos de poção e widget de música.

**Keystrokes:** tecla solta com fundo escuro; pressionada com fundo laranja e letra escura.

### 5.2 Menu de mods (Shift direito)

- Painel central de 720 × 460 sobre o jogo escurecido a 50%
- Mesma grade e mesmas chaves do launcher, para o jogador não reaprender
- Botão "Editar HUD" sempre visível
- Abre em até 120 ms. Esc fecha.

### 5.3 Editor de HUD

- Jogo ao fundo, itens com contorno azul
- Arrastar move, o canto redimensiona, guias aparecem ao alinhar
- Clique direito abre os ajustes do item
- Barra inferior: "Concluir", "Desfazer" e "Restaurar posições"

### 5.4 Widget de música

```
┌──────────────────────────┐
│ ▣  Nome da faixa         │
│    Artista               │
│    ━━━━━━━●───── 1:42    │
└──────────────────────────┘
```

- **Compacto:** só título e progresso
- **Normal:** capa, título, artista e progresso
- **Com letra:** normal, mais a linha atual
- Texto longo termina em reticências; não rola sozinho

### 5.5 Menu principal do Minecraft

- Fundo escuro próprio, com logo e mascote
- Botões: Um jogador, Multijogador, Mods, Opções, Sair
- Player de música no canto inferior

---

## 6. Texto e movimento

### Tom de voz

Curto, claro e com um pouco de graça. Humor só quando deu certo; em erro, seja direto.

| Situação | Certo | Errado |
|---|---|---|
| Conta sem jogo | Esta conta não tem o Minecraft Java. Entre com outra ou compre o jogo no site oficial. | Ops! Algo deu errado :( |
| Sem internet | Sem conexão. Confira sua internet e tente de novo. | Erro 0x80072EFD |
| Tudo pronto | Tudo certo. Dá um toco neles. | Instalação finalizada com sucesso |

### Movimento

- 120 ms para passar o mouse e ligar a chave; 200 ms para abrir um painel
- Só opacidade e posição
- Respeitar a opção do sistema de reduzir movimento
- Nada anima com o launcher em segundo plano

---

## 7. Regras obrigatórias

1. Não usar o logo do Minecraft, letras parecidas com as dele, blocos ou texturas oficiais.
2. Não copiar telas, ícones ou mascotes de Lunar, Badlion, Feather ou outros.
3. Mostrar o aviso de não oficial no login, em Sobre, no site e na página de download, com responsável e contato:
   > NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.
4. Não desenhar loja, capas pagas nem planos. O client é grátis.
5. Texto com contraste mínimo de 4,5. Foco do teclado sempre visível, em azul com 2 px.
6. Toda tela precisa dos estados vazio, carregando e erro.

---

## 8. Entregas

| Etapa | Entrega | Aprovar antes de seguir |
|---|---|---|
| 1 | 3 caminhos de logo e mascote em rascunho | Escolher 1 |
| 2 | Logo final e mascote neutro | Teste em 16 px |
| 3 | Início e Mods em alta fidelidade | Define o estilo do resto |
| 4 | Componentes: botão, chave, card, campo, abas, controle deslizante, aviso | Todos os estados |
| 5 | Demais telas do launcher | |
| 6 | HUD, menu, editor e widget | Teste sobre imagem clara e escura do jogo |
| 7 | Poses restantes e material do Discord | |

**Arquivos**

- Logo e mascote: SVG e PNG
- Ícone do app: ICO com 16, 32, 48 e 256 px; PNG de 1024 px
- Ícones da interface: SVG de 20 px
- Texturas dentro do jogo: PNG em 1x e 2x
- Discord: ícone de 1024 × 1024
- Telas: Figma com as cores e fontes como variáveis

### Critérios de aprovação

- [ ] O logo é reconhecido em 16 px por quem nunca viu
- [ ] Uma pessoa nova encontra o botão Jogar em menos de 3 segundos
- [ ] Ligar um mod leva no máximo 2 cliques a partir do Início
- [ ] O HUD é legível na neve e em uma caverna
- [ ] Nenhuma tela lembra a de um concorrente
