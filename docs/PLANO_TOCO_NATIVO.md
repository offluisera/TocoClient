# Toco Client nativo: especificação para desenvolvimento

- **Para quem:** Antigravity (agente que vai programar) e o dono do projeto
- **O que construir:** um client de Minecraft Java **1.8.9** escrito do zero em **Rust**, sem Java, inspirado no Brasa Client
- **Data:** 30/12/2026
- **Base:** análise do Brasa 0.3.26 com REA e Ghidra, mais os documentos do Toco que já existem nesta pasta

---

## 0. Leia primeiro

### 0.1 Documentos do projeto

| Documento | Papel |
|---|---|
| `docs/PLANO_TOCO_NATIVO.md` (este) | Única fonte de arquitetura, regras e fases |
| `docs/briefing-design-toco.md` | Marca, cores, fontes, mascote, telas e textos |
| `AGENTS.md`, na raiz | Regras curtas do agente. Criado na fase 0 a partir do Anexo A |

O plano anterior (launcher em Tauri com mod Java para a 26.4) foi encerrado em 30/12/2026. O que ainda valia dele está aqui: Discord no Anexo C, Synthonize no Anexo D e regras legais na seção 0.4.

O briefing foi escrito para um launcher separado. Agora as telas são desenhadas pelo próprio jogo; as mudanças estão na seção 8.

### 0.2 Regras que não podem ser quebradas

1. **Não copiar o Brasa.** Dele vêm só ideias de recurso e lições de arquitetura. Nada de código descompilado, textos, texturas, shaders, modelos, nomes de efeitos, chaves ou servidores. Não abra o executável do Brasa para programar o Toco.
2. **Não copiar código da Mojang.** Nada de MCP, código descompilado do Minecraft ou trechos dele. Use a documentação pública do protocolo e testes de comportamento.
3. **Não distribuir arquivos do Minecraft.** Texturas, sons e modelos são baixados dos servidores da Mojang, no PC do jogador. Nunca entram no repositório, nos testes ou no instalador.
4. **Só contas originais.** Sem posse confirmada do jogo, o botão Jogar não libera. Não existe modo offline.
5. **Nenhuma vantagem injusta:** autoclick, aim assist, reach, velocity, ESP, X-ray, macro, remoção do atraso entre cliques, nomes visíveis através de paredes.
6. **Grátis.** Sem loja, capa paga, plano ou anúncio.
7. **Token só no cofre do sistema.** Nunca em arquivo, log ou mensagem de erro.
8. **Nunca dizer que algo funciona sem ter executado.**

Se uma tarefa bater em uma destas regras, pare e avise.

### 0.3 Riscos que o dono precisa conhecer

| Risco | O que fazer |
|---|---|
| **A Microsoft precisa aprovar o app** para ele usar a API do Minecraft. Sem isso, o login responde 403 | Enviar o formulário já na fase 0. É o maior bloqueio externo |
| **Servidores podem recusar um client não oficial.** Antitrapaças comparam o movimento com o do jogo original; uma diferença pequena pode gerar expulsão ou banimento | Testar a física contra o jogo original (seção 7.3). Pedir autorização aos servidores antes do beta. Testar com conta secundária |
| **A situação legal de um client reescrito não é clara.** A EULA trata de mods, não deste caso | Consultar um advogado antes da versão pública |
| **O instalador do Brasa foi enviado ao GitHub** no primeiro commit (`00cec1e`). O histórico local já foi limpo em 30/12/2026; o do GitHub depende do dono | O Antigravity **não** faz push nem reescreve o histórico por conta própria |
| **É um projeto grande.** O Brasa tem ao menos 399 arquivos-fonte | Seguir as fases. Não começar cosméticos antes de o jogo estar correto |

### 0.4 Regras legais e de marca

- **Marca:** "Minecraft" não pode ser a parte dominante do nome, e o logo dele não pode ser usado.
- **Aviso:** o texto oficial aparece no login, em Sobre, no instalador e no site, com responsável e contato (seção 8).
- **Dinheiro:** a EULA restringe lucrar com mods. O Toco é grátis; qualquer mudança exige um advogado.
- **Código dos outros:** outros clients servem de referência de recursos, nunca de código, ícones ou telas.
- **Músicas:** só tocar faixas que o Synthonize tem direito de transmitir.

Links: [EULA](https://www.minecraft.net/pt-br/eula), [diretrizes de uso](https://www.minecraft.net/en-us/usage-guidelines), [login Microsoft](https://minecraft.wiki/w/Minecraft_Wiki:Projects/wiki.vg_merge/Microsoft_Authentication_Scheme), [mods permitidos no Hypixel](https://support.hypixel.net/hc/en-us/articles/6472550754962/).

---

## 1. Produto

**Em uma frase:** um `toco.exe` único, leve, que abre rápido em PC fraco, entra em servidores 1.8.9 e traz HUD, música e Discord prontos.

### 1.1 O que muda em relação ao Brasa

| Tema | Brasa (observado) | Toco |
|---|---|---|
| Linguagem | Rust, sem Java | Igual |
| Versão do jogo | 1.8.9 | Igual |
| Vídeo | DX12, Vulkan e OpenGL via ANGLE | DX12 e Vulkan; OpenGL como reserva, na fase 7 |
| Login | Microsoft e conta só com nick | **Só Microsoft** |
| Tokens | Texto simples em `contas.json` | **Cofre do Windows** |
| Atualização | Manifesto assinado e SHA-256 | Igual em ideia, com chave e formato próprios |
| Executável | Sem assinatura do Windows | Assinar antes da versão pública |
| Música | YouTube via `yt-dlp` | **Synthonize**; nada de baixar do YouTube |
| Loja | Tem | Não tem |
| Telemetria | Ligada, com opção de desligar | **Desligada**, com opção de ligar |
| Variáveis de teste na versão pública | Muitas, inclusive para trocar endereços | Nenhuma: só existem em compilação de desenvolvimento |
| Mascote e identidade | Próprios | Tucano, laranja e azul |

### 1.2 Metas a medir

São alvos, não promessas. Registre o PC usado em cada medição.

| Medida | Alvo |
|---|---|
| Instalador | Até 25 MB |
| Abertura até o menu, com os arquivos já baixados | Até 3 s |
| Memória em jogo, 8 chunks | Até 600 MB |
| FPS em jogo, 8 chunks, vídeo integrado | 120 ou mais |
| Custo do HUD completo | Até 3% do tempo de quadro |
| Mod desligado | Custo zero |

---

## 2. Tecnologia

### 2.1 Ambiente

- Rust estável 1.95 ou mais novo, edição 2024, alvo `x86_64-pc-windows-msvc`
- Windows 10 e 11 primeiro. Linux só depois da fase 7
- **O disco D: tinha só cerca de 9 GB livres em 30/12/2026.** A pasta de compilação pode passar disso. Para não versionar um caminho fixo de Windows no Git (o que quebraria Linux/CI), mantenha `.cargo/config.toml` apenas com aliases portáveis (como `xtask`) e defina `CARGO_TARGET_DIR` no seu Windows (ou em `%USERPROFILE%\.cargo\config.toml`):

```powershell
setx CARGO_TARGET_DIR "C:\toco-target"
```

### 2.2 Bibliotecas

Versões estáveis consultadas no crates.io em 30/12/2026. O resultado do teste de compilação conjunta está na seção 12.

| Área | Biblioteca | Versão | Licença |
|---|---|---|---|
| Vídeo | `wgpu` | 31.0.1 | MIT ou Apache-2.0 |
| Janela e entrada | `winit` | 0.30.13 | Apache-2.0 |
| Matemática | `glam`, `bytemuck` | 0.34.4, 1.25.2 | MIT, Apache-2.0 ou Zlib |
| Texto da interface | `cosmic-text` | 0.19.0 | MIT ou Apache-2.0 |
| Imagens e pacotes | `image`, `zip`, `flate2` | 0.25.10, 9.10.1, 1.2.0 | MIT ou Apache-2.0 |
| Rede do jogo | `tokio` | 1.55.1 | MIT |
| Endereços SRV | `hickory-resolver` | 0.26.4 | MIT ou Apache-2.0 |
| Criptografia do protocolo | `rsa`, `aes`, `cfb8`, `sha1` | 0.10.0, 0.9.4, 0.9.1, 0.11.0 | MIT ou Apache-2.0 |
| Login | `reqwest`, `keyring` | 0.12, 3.6 | MIT ou Apache-2.0 |
| Atualização | `ed25519-dalek`, `sha2` | 3.0.0, 0.11.3 | BSD-3-Clause, MIT ou Apache-2.0 |
| Som | `rodio` | 0.23.0 | MIT ou Apache-2.0 (usa `symphonia`, MPL-2.0) |
| Dados | `serde`, `serde_json` | 1.0.230, 1.0.158 | MIT ou Apache-2.0 |
| Erros e registro | `thiserror`, `tracing` | 2.0.27, 0.1.45 | MIT ou Apache-2.0 |
| Discord | `discord-rich-presence` | 1.2.0 | MIT |
| Testes | `proptest`, `criterion`, `insta` | 1.12.0, 0.8.2, 1.49.0 | MIT ou Apache-2.0 |

`reqwest` e `keyring` ficam nas versões que o código de login existente já usa. Trocar de versão é tarefa separada.

**Não usar:** motor pronto (Bevy), `egui` na interface final, navegador embutido, `unsafe` fora de um módulo isolado e aprovado.

### 2.3 Código que já existe

Há um projeto anterior em `D:\AluraProjects\ClientMine`. Reaproveite por **cópia revisada**, sem alterar a pasta original.

| Origem | Uso no Toco nativo |
|---|---|
| `crates/auth` | Login Microsoft com PKCE, Xbox, XSTS, posse do jogo e `keyring`. Aproveitar |
| `crates/core/src/mojang.rs`, `integrity.rs` | Baixar e conferir arquivos da Mojang. Aproveitar, sem as bibliotecas Java |
| `crates/discord` | Montagem da presença. Aproveitar |
| `crates/music` | Interface `MusicProvider` e `MockProvider`. Aproveitar |
| `crates/core/src/fabric.rs`, `launcher.rs`, `ipc.rs`, `crates/protocol`, `apps/launcher`, `mod/` | Não usar |

**Cuidado com a licença:** essa pasta contém o `OneLauncher-main` (GPL-3.0). Antes de copiar um arquivo, confirme que ele não veio de lá. Na dúvida, reescreva.

---

## 3. Arquitetura

### 3.1 Pacotes

O Brasa separa protocolo, rede, mundo, vídeo, cosméticos e treino em pacotes próprios. O Toco adota a mesma ideia, com divisão própria:

```
TocoClient/
├─ AGENTS.md
├─ Cargo.toml
├─ crates/
│  ├─ toco-protocol   pacotes 1.8.9, VarInt, NBT, texto do chat. Sem rede
│  ├─ toco-net        conexão, criptografia, compressão, SRV, ping
│  ├─ toco-assets     download da Mojang, leitura do jar, modelos, atlas, resource packs
│  ├─ toco-world      blocos, chunks, luz, biomas, colisão, geração de malhas
│  ├─ toco-sim        jogador, física, entidades, inventário, combate, relógio de 20 TPS
│  ├─ toco-render     wgpu: mundo, entidades, partículas, céu, interface
│  ├─ toco-ui         componentes, textos, telas, tema, foco e teclado
│  ├─ toco-mods       HUD e mods, configuração, perfis, regras por servidor
│  ├─ toco-audio      sons do jogo e saída de música
│  ├─ toco-account    login Microsoft e cofre
│  ├─ toco-social     Discord e música (MusicProvider)
│  ├─ toco-update     manifesto assinado e troca do executável
│  └─ toco-client     o toco.exe: junta tudo
├─ assets/            só arte própria do Toco
├─ installer/         script NSIS
├─ tools/             xtask, comparador de física, medição
└─ docs/
```

### 3.2 Quem pode depender de quem

```mermaid
flowchart TD
  client[toco-client] --> mods[toco-mods]
  client --> ui[toco-ui]
  client --> render[toco-render]
  client --> sim[toco-sim]
  client --> world[toco-world]
  client --> assets[toco-assets]
  client --> account[toco-account]
  client --> social[toco-social]
  client --> update[toco-update]
  client --> net[toco-net]
  client --> audio[toco-audio]
  mods --> ui
  mods --> sim
  ui --> render
  render --> world
  render --> assets
  sim --> world
  sim --> protocol[toco-protocol]
  net --> protocol
  world --> protocol
```

- `toco-protocol`, `toco-world` e `toco-sim` **não conhecem** janela, vídeo nem internet (por isso `toco-world` não depende de `toco-assets`; dados de textura/UV entram apenas na camada de `toco-render`). Assim rodam em teste, sem abrir o jogo.
- `toco-mods` lê o estado da simulação, mas **não altera** movimento, mira, cliques nem pacotes.

### 3.3 Threads

| Thread | Faz | Nunca faz |
|---|---|---|
| Principal | Janela, entrada, simulação a 20 TPS, montagem do quadro | Rede, disco, espera |
| Rede (`tokio`) | Socket, criptografia, compressão, leitura de pacotes | Alterar o mundo |
| Malhas (2 ou mais) | Gerar a malha dos chunks a partir de uma cópia | Falar com a placa de vídeo |
| Serviços | Login, download, Discord, atualização | Travar o quadro |
| Som | Tocar | Ler disco durante o combate |

As threads conversam por canais com limite. Se a fila de malhas encher, descarte pedidos antigos do mesmo chunk.

### 3.4 Laço principal

```
a cada quadro:
  ler entrada
  receber pacotes prontos, em ordem
  enquanto acumulado >= 50 ms:
      avançar 1 tick da simulação
      enviar os pacotes desse tick
      acumulado -= 50 ms
  desenhar com interpolação = acumulado / 50 ms
```

- Limite a 10 ticks por quadro, para não travar depois de uma pausa.
- A câmera acompanha o mouse em **todo quadro**. O corpo do jogador é interpolado entre dois ticks.
- Cliques entram em fila com o tick em que ocorreram. Um clique real gera **uma** ação.

---

## 4. Arquivos do jogo

1. Baixar `version_manifest_v2.json` de `piston-meta.mojang.com` e localizar a `1.8.9`.
2. Baixar `client.jar` e o índice de recursos `1.8`. **Conferir o SHA-1 de cada arquivo** antes de usar.
3. Guardar em `%LOCALAPPDATA%\Toco\game\`. Nada é instalado junto com o Toco.
4. Ler do jar só `assets/minecraft/**`. **Nunca** ler, executar ou descompilar os `.class`.
5. Montar um atlas de texturas, com animações e mipmaps que não misturem blocos vizinhos.
6. Resource packs: ler de `resourcepacks/`, zip ou pasta, por cima dos arquivos originais.

Valores de referência, consultados em 30/12/2026: o `client.jar` tem 8.461.484 bytes e SHA-1 `3870888a6c3d349d3771a3e9d16c9bf5e076b908`; os recursos somam cerca de 115 MB. Leia sempre os valores do manifesto; estes servem só para conferência.

**O que o jar não traz:** formas de colisão, dureza, som de cada bloco e regras de física. Isso vira uma tabela própria em `toco-world`, escrita a partir da documentação pública e conferida no jogo original.

**Zip vindo de fora é perigoso.** Recuse caminhos com `..`, caminhos absolutos, arquivos gigantes e excesso de entradas.

---

## 5. Rede e protocolo 1.8.9

Fonte: documentação pública do protocolo **47**, na Minecraft Wiki. **Confirme cada pacote lá antes de escrever; não confie na memória do modelo.**

### 5.1 Conexão

1. Resolver o registro SRV `_minecraft._tcp`; sem ele, usar a porta 25565.
2. Handshake, com versão 47 e o endereço digitado.
3. Login. Se o servidor pedir criptografia:
   - gerar um segredo aleatório de 16 bytes;
   - avisar o servidor de sessão da Mojang com o token do jogador;
   - responder com o segredo cifrado em RSA e ligar AES/CFB8.
4. Ligar a compressão quando o servidor mandar o limite.
5. Entrar no jogo e responder a todo Keep Alive.

O token do jogador só vai para o servidor de sessão da Mojang, **nunca** para o servidor do jogo.

### 5.2 Pacotes por prioridade

| Etapa | Recebidos | Enviados |
|---|---|---|
| Entrar | Join Game, Keep Alive, Disconnect, Plugin Message, Respawn, Position And Look | Client Settings, `MC\|Brand`, Keep Alive, resposta de posição |
| Mundo | Chunk Data, Map Chunk Bulk, Block Change, Multi Block Change, Block Entity | Player, Position, Look |
| Entidades | Spawn, Move, Teleport, Velocity, Metadata, Equipment, Effects, Destroy | Entity Action, Animation |
| Combate | Update Health, Entity Status, Explosion, Combat Event | Use Entity, Player Digging, Block Placement |
| Inventário | Open Window, Set Slot, Window Items, Confirm Transaction | Click Window, Held Item, Close Window |
| Interface | Chat, Title, Scoreboard, Teams, Player List, Tab | Chat, Tab Complete, Client Status |

O `MC|Brand` deve identificar o client com honestidade: `toco`. **Não finja ser o jogo original.**

### 5.3 Segurança

Tudo que vem do servidor é suspeito:

- limite de tamanho por pacote, texto, lista, NBT e dados descomprimidos;
- NBT com profundidade máxima;
- pacote inválido encerra a conexão com mensagem clara, nunca derruba o programa;
- resource pack do servidor só com permissão do jogador, com limite de tamanho e hash conferido;
- link no chat abre só `http` e `https`, depois de confirmação.

---

## 6. Vídeo

### 6.1 Ordem do quadro

1. Céu, sol, lua e estrelas
2. Blocos sólidos
3. Blocos com recorte (folhas, grama)
4. Entidades, itens e blocos especiais
5. Partículas
6. Água, vidro e outros transparentes, de trás para a frente
7. Mão e item
8. Efeitos opcionais
9. HUD e telas

### 6.2 Técnicas

| Técnica | Detalhe |
|---|---|
| Malha por seção de 16×16×16 | Faces escondidas não são geradas |
| Luz suave | Cálculo por vértice, igual ao visual do original |
| Corte por câmera e por visibilidade | Seções fora da tela ou tapadas não são desenhadas |
| Vértice compacto | Meta de até 20 bytes |
| Buffers grandes divididos | Evitar um buffer por chunk |
| Envio limitado por quadro | Sem engasgo ao carregar o mundo |
| Alocação por quadro | Perto de zero, depois de aquecido |

### 6.3 Compatibilidade

- Começar em DX12; se falhar, tentar Vulkan.
- Gravar "iniciando" antes de criar o dispositivo e "ok" depois do primeiro quadro. Se o programa abrir e ainda houver "iniciando", a tentativa anterior travou: tente a outra opção.
- Tratar perda do dispositivo recriando os recursos, sem fechar o jogo.
- Em notebook com duas placas, pedir a de alto desempenho.
- Modos de tela: sem limite, com limite e VSync. Padrão: o de menor atraso disponível.

---

## 7. Simulação

### 7.1 Regra de ouro

**O movimento tem que ser igual ao do 1.8.9.** Uma diferença pequena já pode parecer trapaça para o servidor. Nenhum mod pode mudar a física.

### 7.2 Valores iniciais

Ponto de partida, da documentação pública. **Todos precisam ser confirmados no comparador da seção 7.3.**

| Item | Valor |
|---|---|
| Ticks | 20 por segundo |
| Corpo do jogador | 0,6 × 1,8 |
| Altura dos olhos | 1,62; agachado, 1,54 |
| Gravidade | 0,08 por tick, com arrasto vertical de 0,98 |
| Velocidade inicial do pulo | 0,42 |
| Subida automática de degrau | 0,6 |
| Alcance de ataque no Sobrevivência | 3,0 blocos |
| Alcance de bloco no Sobrevivência | 4,5 blocos |

Respeite a mistura de precisão do original: posição em `f64`, rotação em `f32`. Trocar os tipos gera diferença.

### 7.3 Comparador de física

É a ferramenta mais importante do projeto.

1. Definir roteiros de teclas: andar, correr, pular, agachar, escada, água, gelo, teia, degrau, queda, dano com empurrão.
2. Executar o roteiro no jogo original 1.8.9, em mundo local, e gravar a posição a cada tick.
3. Executar o mesmo roteiro no `toco-sim`.
4. Comparar tick a tick.

**Critério:** diferença máxima de 0,0001 bloco em 200 ticks, em todos os roteiros. As gravações ficam em `tools/physics-traces/` e contêm só números.

### 7.4 Também entra aqui

- Previsão de bloco colocado e quebrado, desfeita se o servidor negar
- Interpolação dos outros jogadores
- Ordem dos pacotes de cada tick igual à do original
- Inventário com confirmação de transação

---

## 8. Interface

Siga o `briefing-design-toco.md`. As telas são desenhadas pelo `toco-ui`, dentro do mesmo programa.

| Tela | Seção do briefing |
|---|---|
| Login | 4.1 |
| Início, com o botão Jogar levando à lista de servidores | 4.2 |
| Mods | 4.3 |
| Música | 4.4, escondida até a API do Synthonize existir |
| Perfis e Ajustes | 4.5 e 4.6 |
| Primeira abertura | 4.7 |
| HUD, menu de mods, editor e menu principal | 5 |

O que muda por não haver mais launcher separado:

- O seletor de versão some: só existe a 1.8.9.
- "Baixando" mostra os arquivos da Mojang.
- "RAM" sai dos ajustes, porque não há Java.
- "Fechar jogo" vira "Sair do servidor".
- "Um jogador" sai do menu principal nas Fases 1–7 (só multijogador; servidor integrado não faz parte do escopo inicial).

**Regras de interface**

- Cores só pelos nomes do tema: `bg` `#0E1116`, `surface` `#171B22`, `border` `#2A303A`, `text` `#F5F3EE`, `text-muted` `#9AA3B0`, `primary` `#FF8A1F`, `accent` `#3DB8FF`, `success` `#4ADE80`, `danger` `#FF5C5C`.
- Laranja é ação, azul é música. Um botão laranja por tela, com texto `#0E1116`.
- Toda tela tem estados carregando, vazio e erro, e funciona pelo teclado.
- Textos em `pt_br` e `en_us`, nunca soltos no código.
- Artes em `Designe/` (cópias otimizadas para embutir ficam em `assets/`). O `toco-icone-pequeno.svg` é a base do ícone. Converta os WebP animados para folhas de quadros quando houver animação.
- Aviso obrigatório no login, em Sobre e no instalador: `NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.`

---

## 9. Mods

### 9.1 Contrato

```rust
pub trait ClientMod {
    fn id(&self) -> &'static str;
    fn category(&self) -> ModCategory;
    fn restriction(&self) -> ServerRestriction;
    fn on_enable(&mut self, ctx: &mut ModContext);
    fn on_disable(&mut self, ctx: &mut ModContext);
    fn on_tick(&mut self, _view: &SimView<'_>) {}
    fn draw_hud(&self, _view: &SimView<'_>, _hud: &mut HudPainter<'_>) {}
}
```

- `SimView` é **somente leitura**. O contrato não oferece forma de mover, mirar, clicar ou enviar pacote.
- Mod desligado sai da lista de execução.
- Cada mod declara suas opções em um esquema: tipo, mínimo, máximo e padrão. O menu é gerado a partir dele.
- Todo item de HUD herda as opções comuns: posição, escala, fundo, borda, raio, sombra, fonte e cores.

### 9.2 Lista e ordem

| Fase | Mods |
|---|---|
| 5 | FPS, CPS, teclas, ping, coordenadas, armadura, poções, item na mão, editor de HUD |
| 6 | Mira personalizada, zoom, placar, toggle sprint, direção, relógio, combo, distância do último golpe (só exibe), saturação, cor do dano, animações 1.7, contorno de bloco, horário e clima visuais, títulos, partículas, desfoque dos menus |
| 6, com selo "Confira o servidor" | Freelook, hitbox, brilho máximo, retrovisor, toggle sneak, tempo da TNT |
| 8 | Capas, asas, pets e efeitos **originais do Toco**; replay; clipes; modo treino |
| **Nunca** | Tudo o que está na regra 5 da seção 0.2 |

### 9.3 Regras por servidor

Uma lista assinada diz quais mods desligar em cada domínio. Ao entrar, o Toco desliga o mod, avisa o motivo e devolve a opção do jogador ao sair. A lista **só pode desligar**, nunca ligar.

### 9.4 Configuração

- `%APPDATA%\Toco\profiles\<nome>.json`, com campo de versão.
- Gravar em arquivo temporário, forçar no disco e trocar. Guardar a cópia anterior.
- Arquivo inválido: usar a cópia, avisar e **não apagar** o original.

---

## 10. Serviços

### 10.1 Conta

- Login no navegador com OAuth e PKCE; código de dispositivo como reserva.
- Depois: Xbox Live, XSTS, Minecraft, posse do jogo e perfil.
- Só o token de renovação vai para o cofre. O de acesso vive na memória.
- Mensagens próprias para: conta sem o jogo, sem perfil Xbox, conta infantil sem família, sem internet, app ainda não aprovado.

### 10.2 Discord

Siga o Anexo C. Nome sempre "Toco Client", com opção de desligar na hora. O servidor atual fica escondido por padrão.

### 10.3 Música

Use `MusicProvider` com `MockProvider`. A API do Synthonize ainda não existe: **não invente endereço**. O que ela precisa oferecer está no Anexo D. A tela fica atrás da opção de compilação `music`.

### 10.4 Atualização

1. Baixar o manifesto por HTTPS, de um endereço da lista permitida.
2. **Verificar a assinatura Ed25519 sobre os bytes exatos do manifesto**, antes de interpretar o JSON.
3. Recusar versão igual ou menor.
4. Baixar o pacote, conferir tamanho e SHA-256.
5. Instalar com troca segura do executável e possibilidade de voltar.

A chave pública vai no programa. **A chave privada fica fora do repositório e do computador de compilação**, sob guarda do dono.

### 10.5 Privacidade

- Telemetria desligada por padrão. Se ligada, envia só desempenho e erros, sem nick, servidor, chat ou caminho de pasta.
- "Reportar problema" mostra o conteúdo antes de enviar.
- O registro local mascara tokens, e-mails, IPs e o nome do usuário do Windows. Há teste para isso.

---

## 11. Fases

**Uma fase por vez.** Só avance quando todos os itens estiverem marcados e o dono tiver aprovado.

### Fase 0. Base

- [ ] `AGENTS.md` do Anexo A na raiz
- [ ] **Dono:** confirmar que o instalador do Brasa saiu do GitHub
- [ ] Workspace com os 13 pacotes, `.gitignore`, `.cargo/config.toml` e licenças
- [ ] `cargo xtask check` roda formatação, clippy e testes
- [ ] CI no GitHub Actions, em Windows
- [ ] **Dono:** app no Azure criado e formulário da Microsoft enviado
- [ ] **Dono:** aplicativo "Toco Client" criado no Discord
- [ ] **Dono:** domínio, marca no INPI e nomes nas redes conferidos

### Fase 1. Arquivos e primeiro bloco

- [ ] Baixa e confere os arquivos da 1.8.9; retoma se a internet cair
- [ ] Janela abre com DX12, com Vulkan como reserva
- [ ] Mostra um chunk de teste com texturas, luz suave e câmera livre
- [ ] Redimensionar, minimizar e trocar de monitor não derruba

### Fase 2. Protocolo

- [ ] VarInt, NBT, chat e pacotes da etapa "Entrar", com testes de ida e volta
- [ ] Teste com dados aleatórios: nenhum pacote derruba o programa
- [ ] Consulta de servidor mostra nome, ícone, jogadores e ping
- [ ] Um teste sem janela entra em servidor local e fica 10 minutos conectado

### Fase 3. Mundo e movimento

- [ ] Login Microsoft completo, com token no cofre
- [ ] Entra em servidor local e desenha o mundo
- [ ] **Comparador de física aprovado em todos os roteiros**
- [ ] Anda 30 minutos em servidor local sem correção de posição inesperada

### Fase 4. Jogo completo

- [ ] Entidades, mão, itens, combate, quebrar e colocar bloco
- [ ] Inventário, baú, fornalha, bancada, bigorna e encantamento
- [ ] Chat, placar, lista de jogadores, títulos, sons e partículas
- [ ] Uma partida inteira de Bed Wars ou Sky Wars, em servidor que autorizou o teste

### Fase 5. Toco

- [ ] Tema, componentes e telas do briefing
- [ ] Mods da fase 5 e editor de HUD
- [ ] Perfis, configuração e regras por servidor
- [ ] Discord aprovado na lista do Anexo C

### Fase 6. Mods e resource packs

- [ ] Mods da fase 6, com selo onde for preciso
- [ ] Resource packs, inclusive com texturas de 64 px ou mais
- [ ] Texturas conectadas e céu personalizado, no formato público de packs

### Fase 7. Beta

- [ ] Instalador por usuário, sem administrador, e desinstalador
- [ ] Atualização assinada, com teste de assinatura falsa e de queda no meio
- [ ] Metas da seção 1.2 medidas em pelo menos 3 PCs
- [ ] OpenGL como reserva
- [ ] Executáveis assinados para o Windows

### Fase 8. Expansão

Decidida pelo retorno do beta: cosméticos gratuitos, replay, clipes, treino, Synthonize, Linux e Android.

---

## 12. Qualidade

### 12.1 Verificações de toda entrega

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo test --workspace
```

### 12.2 Testes por área

| Área | Teste |
|---|---|
| Protocolo e NBT | Ida e volta, dados aleatórios, limites |
| Física | Comparador da seção 7.3 |
| Malhas | Contagem de faces em casos conhecidos |
| Vídeo | Imagem de referência com texturas próprias, nunca da Mojang |
| Configuração | Arquivo quebrado, versão antiga, disco cheio |
| Atualização | Assinatura inválida, versão antiga, hash errado, download parcial |
| Registro | Nenhum token, e-mail ou IP aparece |
| Desempenho | `criterion` para malhas e pacotes; aviso se piorar mais de 10% |

### 12.3 Servidor de teste

Os testes automáticos precisam de um servidor 1.8.9 em `127.0.0.1` sem verificação de conta. Para não violar a regra 4:

- isso existe **só no teste sem janela**, em `tools/`, e recusa qualquer endereço que não seja o próprio computador;
- o `toco.exe` nunca recebe essa opção, nem em compilação de desenvolvimento.

### 12.4 Teste das bibliotecas

Feito em 30/12/2026, com Rust 1.101.0 no Windows: um projeto vazio com as bibliotecas da seção 2.2 passou em `cargo check --all-targets`.

- **O que isso prova:** as versões se resolvem e compilam juntas.
- **O que não prova:** que abrem janela, desenham ou conectam. Isso é testado nas fases.
- A primeira verificação levou 5 min 31 s e ocupou 546 MB. A compilação completa do projeto será maior.
- `sha1` ficou na 0.11.0 e `tracing-subscriber` na 0.3.24.
- O `rodio` 0.23.0 usa o `symphonia` 0.5.5. Não adicione o 0.6 separado sem necessidade, para não ter duas versões.
- Grave o `Cargo.lock` no repositório.

---

## 13. Como usar no Antigravity

1. Abra `D:\TocoClient` como projeto.
2. Use **uma conversa por item** da fase, e aponte a seção deste arquivo.
3. Escolha o modelo pela tabela abaixo.
4. Revise e faça o commit antes de começar o próximo item.

| Tarefa | Modelo sugerido | Raciocínio |
|---|---|---|
| Arquitetura, protocolo, física, login e atualização | Gemini 4 Carbon ou Claude Opus 5.5 | High |
| Vídeo e geração de malhas | Claude Sonnet 5.5 ou Gemini 4 Neon | Medium |
| Demais partes em Rust | Gemini 4 Neon | Medium |
| Telas e componentes | Gemini 4 Neon | Low |
| Testes, textos e ajustes pequenos | Gemini 4 Hydrogen | Low |
| Erro não resolvido em 2 tentativas | Claude Opus 5.5 | High |

É um ponto de partida adaptado do plano anterior; confira os modelos no seletor.

**Para gastar menos:** aponte o arquivo exato, rode só os testes do pacote alterado durante o trabalho e o conjunto completo no fim, desligue servidores MCP sem uso e não crie subagentes sem necessidade.

### Primeiro prompt

```
Leia docs/PLANO_TOCO_NATIVO.md, seções 0, 2, 3 e o Anexo A. Execute só a Fase 0.

Crie o AGENTS.md na raiz com o conteúdo do Anexo A, o workspace com os 13 pacotes
da seção 3.1, o .cargo/config.toml e o comando "cargo xtask check".
Cada pacote começa só com a documentação do seu papel e um teste simples.
Não implemente nada das próximas fases. Não mexa em Designe/ nem nos documentos
que já existem em docs/. Não faça commit.

No fim, rode as três verificações da seção 12.1 e mostre a saída real.
Liste o que depende de mim.
```

### Prompt para as próximas tarefas

```
Leia o AGENTS.md e a seção <N> de docs/PLANO_TOCO_NATIVO.md.
Tarefa: <um item da Fase X>.
Antes de escrever, mostre um plano curto: arquivos, riscos e como vai testar.
Confirme o protocolo e as APIs na documentação oficial e cite o link.
Não avance para outro item. No fim, rode as verificações e diga o que não foi testado.
```

### Prompt de revisão

```
Revise só as mudanças atuais. Não edite nada. Procure:
1. quebra das regras da seção 0.2;
2. token ou dado pessoal em log, arquivo ou erro;
3. dado do servidor usado sem limite de tamanho;
4. rede, disco ou alocação grande no quadro;
5. mudança na física sem o comparador.
Responda com arquivo, linha e gravidade.
```

---

## 14. Decisões do dono

| # | Pergunta | Enquanto não houver resposta |
|---|---|---|
| 1 | O código será aberto? Com qual licença? | Repositório privado, sem licença pública |
| 2 | Quais servidores vão autorizar os testes? | Testar só em servidor local |
| 3 | Haverá cosméticos na versão 1? | Não, ficam para a fase 8 |
| 4 | Em que linguagem e servidor roda o Synthonize? Usuários do Toco vão precisar de convite? | Música fica escondida |

---

## Anexo A. `AGENTS.md` para a raiz

```md
# Toco Client: regras do projeto

Client nativo de Minecraft Java 1.8.9 em Rust. Grátis, só para contas originais.
Plano completo: docs/PLANO_TOCO_NATIVO.md. Visual: docs/briefing-design-toco.md.
Não existe launcher separado, Tauri, Svelte, Fabric nem Java neste projeto.
Responda em português. Código, nomes e commits em inglês.

## Nunca
1. Copiar código, texto ou arte do Brasa ou de outro client, nem código descompilado do Minecraft.
2. Colocar arquivos do Minecraft no repositório, nos testes ou no instalador.
3. Criar modo offline ou pular a checagem de posse do jogo.
4. Criar autoclick, aim assist, reach, velocity, ESP, X-ray, macro ou remoção do atraso de clique.
5. Deixar um mod alterar movimento, mira, clique ou pacote.
6. Gravar token, senha ou segredo em log, arquivo ou código.
7. Criar loja, item pago ou anúncio.
8. Fingir ser o jogo original para o servidor.
Se um pedido bater em uma destas regras, pare e avise.

## Rust
- Sem unwrap() ou expect() fora de testes. Erros com thiserror.
- unsafe só com aprovação e comentário explicando.
- toco-protocol, toco-world e toco-sim não conhecem janela, vídeo ou internet.
- Dado vindo de servidor, zip ou arquivo sempre tem limite de tamanho.
- Nada de rede, disco ou espera na thread principal.
- Dependência nova: diga o motivo, a licença e a versão conferida no crates.io.

## Física
- Mudou toco-sim? Rode o comparador. Sem ele, a tarefa não está pronta.

## Interface
- Cores só pelos nomes do tema. Laranja é ação, azul é música.
- Textos em pt_br e en_us. Toda tela tem carregando, vazio e erro.

## Discord e música
- Nome sempre "Toco Client". Desligar remove a atividade na hora. Servidor escondido por padrão.
- Discord fechado não gera erro nem trava.
- A API do Synthonize não existe: use MockProvider e não invente endereço.

## Como trabalhar
1. Faça só o item pedido. Melhoria extra vira sugestão no fim.
2. Mais de 3 arquivos? Mostre um plano curto antes.
3. Confirme protocolo e APIs na documentação oficial.
4. Falhou 2 vezes do mesmo jeito? Pare e explique.
5. Commit, push e exclusão de arquivos só com autorização.

## Antes de terminar
Rode cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings
e cargo test --workspace. Nunca diga que passou sem ter rodado.
Termine com: o que mudou, como testar, o que não foi testado.

## Commits
tipo(área): resumo. Exemplo: feat(net): add packet compression
```

## Anexo B. O que foi visto no Brasa

Serve de referência de escopo, **não de código**. Detalhes em `D:\AluraProjects\VideosYTB\docs\ENGENHARIA_REVERSA_BRASA_0.3.26.md`.

| Observação | Lição para o Toco |
|---|---|
| 7 pacotes próprios e 317 arquivos no pacote principal | Dividir melhor a parte central |
| Esquema de opções com 74 grupos e 951 chaves | Gerar o menu de mods a partir do esquema |
| Marcadores de falha por tipo de renderizador | Reserva automática depois de travamento |
| Arquivo de configuração trocado de forma segura | Mesmo cuidado em perfis |
| Manifesto de atualização e regras assinados | Assinar os dois |
| Tokens em texto simples | Usar o cofre do Windows |
| Dados sensíveis mascarados no registro | Mesma ideia, com testes |
| Instalação por usuário, sem administrador | Mesmo modelo |

## Anexo C. Discord

Com o client aberto, o perfil do jogador mostra **Jogando Toco Client**, com o logo e o tempo de jogo. Vem ligado e pode ser desligado em Ajustes > Discord.

| Momento | Linha 2 (`details`) | Linha 3 (`state`) |
|---|---|---|
| Baixando arquivos | Preparando o jogo | Baixando |
| Menu | Minecraft 1.8.9 · Perfil PvP | No menu |
| Em servidor | Minecraft 1.8.9 · Perfil PvP | Multijogador |
| Com música | Igual ao momento atual | Ouvindo e o nome da faixa |

**Configuração**

1. Criar o aplicativo no Discord Developer Portal com o nome exato **Toco Client**.
2. Enviar o logo em 1024 × 1024 como imagem grande.
3. Usar o tipo "Jogando" e a hora de início.
4. Até dois botões: "Baixar o Toco" e "Entrar no Discord". Só as outras pessoas os veem.

**Pronto quando**

- [ ] Outra conta vê "Toco Client", o logo e o tempo de jogo
- [ ] Os botões abrem os links certos na outra conta
- [ ] Desligar em Ajustes remove a atividade na hora
- [ ] Abrir o Discord depois do jogo também funciona
- [ ] Fechar o jogo remove a atividade

**Depois do beta:** vínculo de conta por OAuth2, com a permissão mínima `identify`. O segredo fica só no servidor, nunca no client.

Referência: [Rich Presence](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence).

## Anexo D. Synthonize

A API é um projeto à parte e ainda não existe. Ela precisa de login OAuth com PKCE no navegador, renovação e cancelamento de token e limite de requisições.

| Endpoint sugerido | Para quê |
|---|---|
| `GET /v1/me` | Conta conectada |
| `GET /v1/me/playlists` | Playlists |
| `GET /v1/search?q=` | Busca |
| `GET /v1/tracks/{id}/stream` | Endereço temporário do áudio |
| `GET /v1/tracks/{id}/lyrics` | Letra sincronizada |

São sugestões para quem criar a API. **O client não deve chamá-las antes de existirem.**

No jogo: widget com capa, título, artista e progresso; teclas para tocar, pausar, avançar e volume; painel com busca e playlists; letra opcional no HUD; volume que abaixa em combate, desligado por padrão.
