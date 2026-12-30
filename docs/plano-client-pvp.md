# Client de PvP para Minecraft Java: plano do projeto

Client leve, com mods de PvP, Synthonize embutido e Discord vinculado. Só para contas originais.
Pesquisa feita em 24/12/2026. Nome escolhido: **Toco Client**.

## Decisões em resumo

| Tema | Decisão |
|---|---|
| Nome | Toco Client, mascote tucano |
| Launcher | Rust + Tauri 2 |
| Mod dentro do jogo | Java 25 + Fabric (não dá para ser em Rust, ver seção 3) |
| Primeira versão suportada | 26.4.x; a 1.8.9 entra na fase 5 |
| Música | O áudio toca no processo em Rust; o mod só mostra e controla |
| Discord | **Obrigatório:** aparecer como "Toco Client" no perfil do jogador. Vínculo de conta depois |
| Login | Apenas Microsoft, com checagem de posse do jogo |
| Antigravity | Um modelo por conversa; subagentes só para revisão |

---

## 1. Nome, mascote, cores e domínio

### Escolhido: Toco Client

- **Mascote:** o tucano-toco. O bico enorme vira um ícone reconhecível até em 16 px.
- **Por que funciona:** são duas sílabas, lidas igual em português, inglês e espanhol. E "toco" também é "eu toco (música)", o que conversa direto com o Synthonize.
- **Atenção:** "levar um toco" é gíria para ser rejeitado ou bloqueado. Dá para usar a favor ("Dá um toco neles"), mas decida isso de propósito.

### Opções consideradas

| Nome | Mascote | Cores | Domínios para checar | Busca por client com o mesmo nome |
|---|---|---|---|---|
| **Toco** | Tucano | Laranja, carvão, azul | tococlient.com, tococlient.com.br, toco.gg | Nenhum encontrado |
| **Mako** | Tubarão-mako, conhecido pela velocidade | Azul elétrico, grafite, branco | makoclient.com, mako.gg | Nenhum encontrado (há um mod antigo e um resource pack) |
| **Manta** | Raia-manta | Roxo, azul-noite, ciano | mantaclient.com, manta.gg | Nenhum encontrado |
| **Grilo** | Grilo: salta e canta | Verde-limão, preto | griloclient.com, grilo.gg | Não pesquisado |
| **Koda** | Urso | Âmbar, marrom-escuro, creme | kodaclient.com, koda.gg | Não pesquisado |

**Descartados:**

- **Orca:** já existe um Orca Client de Minecraft.
- **Kiwi:** já existe o KiwiClient.
- **Tatu:** já é um projeto de autenticação de Minecraft ligado a modo offline, o oposto da sua proposta.
- **Axolotl:** já existe o AxolotlClient, também de PvP.

> Os domínios **não foram verificados**. Antes de fechar o nome, cheque o `.com.br` no registro.br, os demais em um registrador, a marca no INPI e os @ no Discord, Instagram, YouTube e GitHub.

### Paleta do Toco

As cores saem do próprio tucano: plumagem preta, peito claro, bico laranja e pele azul em volta do olho.

| Token | Hex | Uso |
|---|---|---|
| `bg` | `#0E1116` | Fundo |
| `surface` | `#171B22` | Cards e painéis |
| `border` | `#2A303A` | Divisórias |
| `text` | `#F5F3EE` | Texto principal |
| `text-muted` | `#9AA3B0` | Texto secundário |
| `primary` | `#FF8A1F` | Botão Jogar, item ativo |
| `accent` | `#3DB8FF` | Links, foco, player de música |
| `success` | `#4ADE80` | Online, mod ligado |
| `danger` | `#FF5C5C` | Erro |

- Texto sobre `primary` é sempre `#0E1116`. Branco sobre laranja fica ilegível.
- O laranja aparece em uma ação por tela. Se tudo for laranja, nada chama atenção.
- Sem blur e sem gradiente animado: custam GPU e o client promete leveza.
- No HUD dentro do jogo, use fundo `#0E1116` com 60% de opacidade e texto claro.

---

## 2. Regras que podem derrubar o projeto

Resolva estes pontos antes de escrever muito código.

1. **Aprovação do login Microsoft.** Apps novos no Azure precisam pedir permissão por formulário para usar a API do Minecraft. Sem ela, `api.minecraftservices.com` responde 403. **Peça no primeiro dia.**
2. **Não distribuir o jogo.** A EULA permite distribuir mods originais, mas não versões modificadas do Minecraft. O launcher baixa o jogo dos servidores da Mojang, no PC do jogador, e aplica o mod por cima.
3. **Dinheiro.** A EULA diz que você não pode vender seus mods nem tentar lucrar com eles. As diretrizes também proíbem servidores de vender capas. Planeje o client **grátis** e não crie loja sem permissão escrita ou um advogado.
4. **Marca.** "Minecraft" não pode ser a parte dominante do nome, e o logo não pode ser usado. O site e o launcher precisam de um aviso visível, com responsável e contato. O aviso oficial é em inglês; confira o texto exato nas diretrizes:
   > NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.
5. **Regras dos servidores.** O Hypixel aceita mods de desempenho e estética, e proíbe automação e vantagem injusta. Freelook e minimapa com jogadores são problema em vários servidores.
6. **Código dos outros.** Feather, Lunar, Badlion e similares servem de referência de recursos. Não copie código, ícones ou telas. Cheque a licença de cada mod antes de incluir.
7. **Direitos das músicas.** Levar o Synthonize para dentro do jogo aumenta a exposição do catálogo. Só transmita faixas que o Synthonize tem direito de tocar.

---

## 3. Arquitetura

### Rust serve? Sim, em parte

O Minecraft Java roda na JVM, então o mod precisa ser em Java ou Kotlin. O Rust fica com todo o resto: launcher, downloads, login, música e Discord. É onde ele mais ajuda, porque nada disso pesa dentro do jogo.

```
┌──────────────── Toco Launcher (Rust + Tauri 2) ────────────────┐
│ Login Microsoft │ Download e perfis │ Player Synthonize │ Discord │
└───────────────────────────────┬────────────────────────────────┘
                 WebSocket em 127.0.0.1
               porta aleatória + token por sessão
┌───────────────────────────────┴────────────────────────────────┐
│ Toco Mod (Java 25 + Fabric), dentro do Minecraft               │
│ HUD │ Menu de mods │ Mods de PvP │ Widget de música            │
└────────────────────────────────────────────────────────────────┘
```

### Stack

| Parte | Tecnologia | Motivo |
|---|---|---|
| Interface do launcher | Tauri 2 + Svelte + TypeScript | Usa o WebView do sistema, sem embutir um Chromium |
| Núcleo | Rust, `tokio`, `reqwest` | Downloads em paralelo com pouca memória |
| Áudio | `symphonia` + `rodio` | Decodifica e toca fora da JVM |
| Segredos | `keyring` | Tokens no cofre do sistema, nunca em arquivo de texto |
| Mod | Java 25, Fabric Loader, Fabric API, Mixin | O Minecraft 26.x exige Java 25 |

### Vulkan: cuidado com o HUD

Desde a 26.4, de 8/12/2026, o Minecraft usa **Vulkan por padrão**. Desenhe tudo pelas APIs de renderização do próprio jogo. **Chamada direta de OpenGL (`GL11`, `glBegin`) é proibida no projeto.** Tutoriais antigos, e modelos de IA treinados neles, vão sugerir isso.

### Por que começar pela 26.4.x e não pela 1.8.9

A 1.8.9 ainda importa muito para PvP, mas usa outro Java, outro renderizador e outras ferramentas: é quase um segundo mod. Valide o produto em uma versão e depois porte. Antes de começar, confirme se o Sodium já está estável na 26.4.x; se não estiver, use a 26.3.

### Metas de leveza

São alvos a medir, não promessas:

- Instalador abaixo de 20 MB
- Launcher abaixo de 150 MB de RAM com o jogo aberto
- HUD completo custando menos de 3% de FPS contra o mesmo perfil sem o mod
- Mod desligado custa zero: não registra evento nem desenha

---

## 4. Recursos

### Launcher

- Login Microsoft com várias contas
- Botão Jogar, escolha de versão e perfis
- Ajuste de RAM com sugestão automática
- Instalação de Java e Fabric sem o usuário perceber
- Player do Synthonize e status do Discord
- Atualização automática assinada

### Mods de PvP

| Prioridade | Mods |
|---|---|
| MVP | FPS, CPS, keystrokes, ping, coordenadas, armadura, efeitos de poção, editor de HUD |
| Depois | Mira customizada, zoom, cor do hit, scoreboard, contador de combo, toggle sprint, horário |
| Conferir a regra do servidor | Freelook, minimapa, toggle sneak |
| **Nunca** | Autoclick, aim assist, reach, velocity, ESP, X-ray, macros |

Mantenha uma lista remota de mods bloqueados por servidor, para desligá-los sozinho ao entrar.

### Só contas originais

1. OAuth da Microsoft → Xbox Live → XSTS → Minecraft Services
2. `GET /entitlements/mcstore` confirma que a conta tem o jogo
3. `GET /minecraft/profile` traz nome e UUID
4. Sem posse do jogo, o botão Jogar não libera. **Não existe modo offline para conta nunca validada.**

Trate com mensagem clara: conta sem Minecraft, conta sem perfil Xbox, conta infantil que precisa ser adicionada a uma família e jogador do Game Pass que nunca abriu o launcher oficial.

---

## 5. Integração com o Synthonize

O áudio toca no launcher, em Rust. Assim a música não pesa na JVM, não para na troca de mundo e não exige o app do Synthonize aberto.

**Fluxo**

1. O usuário conecta o Synthonize no launcher, uma vez. O login abre no navegador (OAuth com PKCE) e o client nunca vê a senha.
2. O launcher recebe um token só com as permissões necessárias.
3. O launcher toca o áudio e envia o estado ao mod.
4. O mod mostra o widget e devolve comandos.

**A API do Synthonize ainda não existe.** Ela é um projeto à parte e precisa ficar pronta antes da fase 3 terminar. Até lá, o client usa um player simulado (`MockProvider`), e a tela de música fica desligada nas versões públicas.

**O que a API precisa oferecer**

Além dos endpoints abaixo, ela precisa de login OAuth com PKCE, renovação e cancelamento de token e limite de requisições.

| Endpoint sugerido | Para quê |
|---|---|
| `GET /v1/me` | Conta conectada |
| `GET /v1/me/playlists` | Playlists |
| `GET /v1/search?q=` | Busca |
| `GET /v1/tracks/{id}/stream` | URL temporária do áudio |
| `GET /v1/tracks/{id}/lyrics` | Letra sincronizada |

**Mensagens entre launcher e mod**

```json
{ "type": "music.state", "track": "Nome", "artist": "Artista", "positionMs": 42000, "durationMs": 180000, "playing": true }
{ "type": "music.command", "action": "next" }
```

**No jogo**

- Widget com capa, título, artista e progresso
- Teclas para tocar, pausar, avançar e ajustar o volume
- Painel com busca e playlists
- Letra ao vivo como linha opcional no HUD
- Volume abaixa sozinho em combate (opcional, desligado por padrão)

**Convite:** hoje o Synthonize pede código. Decida se usuários do client entram sem código ou se o client distribui convites.

---

## 6. Discord

| Etapa | O que faz | Precisa de login? |
|---|---|---|
| 1. Rich Presence (**obrigatório**) | Mostra "Jogando Toco Client", versão e música | Não, basta o Discord aberto no PC |
| 2. Vínculo de conta | Liga a conta ao perfil via OAuth2 e libera cargo no seu servidor | Sim |
| 3. Social SDK | Amigos e convites dentro do client | Sim |

### Requisito: o Toco Client aparece no Discord

Com o client aberto, o perfil do jogador mostra **Jogando Toco Client**, com o logo do Toco. Vem ligado por padrão e pode ser desligado em Ajustes > Discord.

```
Jogando
[logo]  Toco Client
        Minecraft 26.4.1 · Perfil PvP
        Ouvindo Maré Alta
        00:42 de jogo
```

| Momento | Linha 2 (`details`) | Linha 3 (`state`) |
|---|---|---|
| Launcher aberto | No launcher | Escolhendo o perfil |
| Abrindo o jogo | Abrindo o Minecraft 26.4.1 | Perfil PvP |
| Menu do jogo | Minecraft 26.4.1 · Perfil PvP | No menu |
| Um jogador | Minecraft 26.4.1 · Perfil PvP | Um jogador |
| Multijogador | Minecraft 26.4.1 · Perfil PvP | Multijogador |
| Com música tocando | Igual ao momento atual | Ouvindo e o nome da faixa |

**Como configurar**

1. Criar o aplicativo no Discord Developer Portal com o nome exato **Toco Client**. É esse nome que aparece na primeira linha.
2. Enviar o logo em 1024 × 1024 como imagem grande.
3. Usar o tipo "Jogando" e a hora de início, para o Discord contar o tempo.
4. Adicionar até dois botões: "Baixar o Toco" e "Entrar no Discord". Só as outras pessoas veem os botões, não o próprio jogador.
5. Enviar a atividade pelo launcher, em Rust (`crates/discord`). O mod só avisa o que mudou.

**Comportamento**

- Discord fechado não gera erro nem trava. O client tenta de novo em silêncio.
- Fechou o launcher e o jogo? A atividade some.
- Atualizar só quando algo mudar, nunca a cada frame.
- O jogador precisa ter o compartilhamento de atividade ligado no Discord. Se não aparecer, Ajustes explica como ligar.
- A linha de música só entra quando a integração com o Synthonize estiver ativa.

**Pronto quando**

- [ ] Outra conta vê "Toco Client", o logo e o tempo de jogo
- [ ] Os dois botões abrem os links certos na outra conta
- [ ] Desligar em Ajustes remove a atividade na hora
- [ ] Abrir o Discord depois do jogo também funciona
- [ ] Foi testado se o Discord detecta o Minecraft ao mesmo tempo e mostra as duas atividades

### Regras

- Mostrar o servidor em que o jogador está fica **desligado por padrão**.
- O segredo do OAuth fica só no backend, nunca no launcher.
- Peça o mínimo de permissões: `identify` resolve o vínculo básico.

---

## 7. Antigravity: como gastar menos

### Mais agentes não significa menos tokens

Um usuário mediu, em novembro de 2026, agentes customizados (`--agent`) gastando cerca de **4x mais cota do Gemini** que o agente padrão na mesma tarefa. O relato inclui subagentes. É um teste de usuário, não um dado oficial, então meça no seu plano.

Além disso, o campo `model` de um subagente aceita só `inherit`, `flash` ou `pro`. **Não dá para fixar Claude em um subagente.** O modelo se escolhe por conversa.

**Estratégia:** uma conversa por tarefa, com o modelo certo, e as regras em `AGENTS.md`.

### Qual modelo para cada tarefa

| Tarefa | Modelo | Raciocínio |
|---|---|---|
| Arquitetura, protocolo, segurança do login | Gemini 4 Carbon ou Claude Opus 5.5 | High |
| Mixins e renderização | Claude Sonnet 5.5 ou Gemini 4 Neon | Medium |
| Núcleo em Rust | Gemini 4 Neon | Medium |
| Função que cruza launcher e mod | Orchestrator | Fixo |
| Telas em Svelte | Gemini 4 Neon | Low |
| Testes, textos, traduções, ajustes pequenos | Gemini 4 Hydrogen | Low |
| Bug que o Gemini não resolveu em 2 tentativas | Claude Opus 5.5 | High |

Seu plano é pago, então estes modelos devem aparecer para você (confira no seletor; teste gratuito do Pro tem menos opções). A divisão de tarefas acima é uma sugestão de partida.

### Hábitos que economizam

1. Uma conversa nova por tarefa, com `/compact` entre etapas longas.
2. Aponte os arquivos: "edite `cps.java`" gasta menos que "arrume o CPS".
3. Rode só o teste do módulo alterado. A cota conta trabalho feito, não número de mensagens.
4. `AGENTS.md` curto; detalhes em `.agents/rules/` e `.agents/skills/`.
5. Desligue servidores MCP que não estiver usando.
6. Confira o gasto em Settings > Models & Usage.

### Regras do projeto

Ficam no arquivo `AGENTS.md`, entregue à parte. Coloque na raiz do repositório; o Antigravity lê sozinho.

### Subagente de revisão

Crie só este no começo. Ele apenas lê, então o custo fica controlado.

Arquivo `.agents/agents/revisor.md`:

```md
---
name: revisor
description: Revisa mudanças antes do merge. Procura vazamento de token, OpenGL direto, trapaça e quebra de protocolo.
tools:
  - view_file
  - grep_search
mainAgent: false
model: flash
---

Leia apenas os arquivos alterados. Não edite nada.
Verifique:
1. Token ou segredo em log, arquivo ou código.
2. Uso de GL11 ou de qualquer chamada OpenGL direta.
3. Recurso que automatize ação ou dê vantagem injusta.
4. Mensagem diferente do que está em protocol/.
5. Trabalho pesado feito a cada frame.
Responda em até 10 linhas, com arquivo e linha de cada problema.
```

---

## 8. Fases

Cada fase termina com algo que roda.

| Fase | Entrega | Pronta quando |
|---|---|---|
| 0. Base | Domínio e marca checados, formulário da Microsoft enviado, repositório e `AGENTS.md` | O pedido de acesso foi enviado |
| 1. Mod | FPS, CPS, keystrokes e editor de HUD | Roda no **launcher oficial** com Fabric |
| 2. Launcher | Login, download, botão Jogar e **Toco Client no Discord** | Um PC limpo abre o jogo sem instalar mais nada, e outra conta vê "Toco Client" no perfil |
| 3. Música | API do Synthonize, player no launcher e widget no jogo | Troca de faixa pelo teclado durante a partida |
| 4. Discord e beta | Vínculo de conta, cargo no servidor, atualização automática | Testadores usam sem ajuda |
| 5. Expansão | 1.8.9, mais mods, Social SDK | Decidido pelo retorno do beta |

A fase 1 usa o launcher oficial de propósito: o mod avança enquanto a Microsoft não responde.

### Primeiras tarefas

- [ ] Checar domínio, INPI e redes do nome Toco
- [ ] Criar o app no Azure e enviar o formulário de acesso
- [ ] Criar o repositório com as pastas do `AGENTS.md`
- [ ] Confirmar o Sodium na 26.4.x
- [ ] Criar o aplicativo "Toco Client" no Discord Developer Portal
- [ ] Definir o protocolo em `protocol/`
- [ ] Fazer o mod "olá mundo" com o contador de FPS

### Primeiro prompt para o Antigravity

Use o Gemini 4 Neon, raciocínio Medium:

```
Leia o AGENTS.md. Crie apenas a pasta mod/ com um mod Fabric para Minecraft 26.4.1 e Java 25.
Entregue um módulo: contador de FPS no canto superior esquerdo, com liga e desliga por tecla.
Use somente a API de HUD do Fabric e do Minecraft, sem OpenGL direto.
Confirme as versões de Loader, API e Loom na documentação do Fabric antes de escrever.
Rode ./gradlew build e corrija até compilar. Não crie launcher ainda.
```

---

## 9. Decisões

**Fechadas:** nome Toco Client; plano pago no Antigravity; API do Synthonize será criada.

**Em aberto**

1. Em que linguagem e servidor roda o Synthonize hoje? Isso define como criar a API.
2. Usuários do client precisam de código de convite para o Synthonize?

---

## Fontes

- [EULA do Minecraft](https://www.minecraft.net/pt-br/eula)
- [Diretrizes de uso do Minecraft](https://www.minecraft.net/en-us/usage-guidelines)
- [Autenticação Microsoft, Minecraft Wiki](https://minecraft.wiki/w/Minecraft_Wiki:Projects/wiki.vg_merge/Microsoft_Authentication_Scheme)
- [Fabric para 26.4](https://fabricmc.net/2026/12/08/264.html)
- [Vulkan na 26.4](https://mc-node.net/blog/en/minecraft-26-4-vulkan-renderer/)
- [Mods permitidos no Hypixel](https://support.hypixel.net/hc/en-us/articles/6472550754962/)
- [Rich Presence do Discord](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence)
- [Relato do gasto 4x no Antigravity](https://discuss.ai.google.dev/t/antigravity-cli-custom-agents-agent-use-4x-the-gemini-quota-of-the-default-agent-reproduced-on-1-5-18/206231)
- [Guia do Antigravity (não oficial)](https://flaviocopes.com/antigravity/)
