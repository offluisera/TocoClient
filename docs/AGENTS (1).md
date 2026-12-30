# Toco Client: regras do projeto

Client de PvP para Minecraft Java, grátis, só para contas originais.
Launcher em Rust + Tauri 2 + Svelte. Mod em Java 25 + Fabric para Minecraft 26.4.x.
Responda em português. Código, nomes e commits em inglês.

## Pastas

- `apps/launcher`: interface Tauri + Svelte
- `crates/core`: downloads, perfis, execução do jogo
- `crates/auth`: login Microsoft
- `crates/music`: player do Synthonize
- `crates/discord`: Rich Presence e vínculo de conta
- `mod/`: mod Fabric
- `protocol/`: mensagens entre launcher e mod (fonte da verdade)
- `docs/`: plano e briefing de design

## Nunca

1. Criar recurso que automatize ação ou dê vantagem injusta: autoclick, aim assist, reach, velocity, ESP, X-ray, macro.
2. Criar modo offline, conta pirata ou qualquer caminho que pule a checagem de posse do jogo.
3. Colocar arquivos, código ou texturas do Minecraft no repositório ou no instalador. O launcher baixa tudo dos servidores da Mojang.
4. Copiar código, ícones ou telas de Lunar, Badlion, Feather ou outro client.
5. Chamar OpenGL direto (`GL11`, `glBegin` etc.). O jogo usa Vulkan por padrão: use só as APIs de renderização do Minecraft e do Fabric.
6. Gravar token, senha ou segredo em log, arquivo ou código.
7. Criar loja, capa paga, anúncio ou plano pago.
8. Usar o nome Minecraft como marca, ou o logo dele.

Se um pedido bater em uma destas regras, pare e avise.

## Segurança

- Tokens só no cofre do sistema, via `keyring`.
- Login no navegador, com OAuth. O client nunca pede nem vê senha.
- O segredo do OAuth do Discord fica só no backend.
- WebSocket só em `127.0.0.1`, porta aleatória e token novo por sessão. Recuse conexão sem token.
- Confira o hash de todo arquivo baixado antes de usar.
- Atualização do launcher sempre assinada.
- Servidor em que o jogador está: não mostrar no Discord por padrão.

## Desempenho

- Mod desligado não registra evento, não desenha e não aloca.
- Nada de rede, disco ou alocação grande dentro do desenho de cada frame.
- Áudio toca no Rust, nunca na JVM.
- Rede e disco fora da thread principal do jogo e da interface.
- Animação só com opacidade e posição.

## Rust

- Sem `unwrap()` ou `expect()` fora de testes.
- Erros com `thiserror` nos crates; mensagem clara em português na interface.
- `unsafe` só com aprovação e comentário explicando.
- Comandos Tauri são finos: a lógica fica nos crates.

## Mod

- Cada mod é uma classe própria, com `onEnable`, `onDisable` e configuração.
- Prefira eventos do Fabric. Mixin só quando não houver evento, e o menor possível.
- Nunca use `@Overwrite`.
- Todo texto vai para os arquivos de idioma: `pt_br` e `en_us`.
- Mods que servidores podem proibir levam a marca `serverRestricted`.

## Interface

- Siga `docs/briefing-design-toco.md`. Use os tokens de cor, nunca hex solto.
- Laranja é ação, azul é música. Um botão laranja preenchido por tela.
- Texto sobre laranja: `#0E1116`.
- Toda tela tem estado vazio, carregando e erro.
- Tudo funciona pelo teclado, com foco visível.

## Synthonize

- A API ainda não existe. Programe contra a interface `MusicProvider` em `crates/music`.
- Até ela existir, use `MockProvider` com áudio livre de direitos.
- Não invente endpoint nem use endereço real do Synthonize.
- A tela de música fica atrás da flag `music`, desligada nas versões públicas.

## Discord

- Obrigatório: com o client aberto, o perfil mostra "Jogando Toco Client", com logo e tempo de jogo.
- O nome é sempre "Toco Client". Nunca "Minecraft" na primeira linha.
- Ligado por padrão, com opção de desligar que remove a atividade na hora.
- Só `crates/discord` fala com o Discord. O mod envia o estado pelo protocolo.
- Discord fechado não pode gerar erro visível nem travar. Tente de novo em segundo plano.
- Atualize só quando o estado mudar.
- Textos e estados: seção 6 de `docs/plano-client-pvp.md`.

## Protocolo

- Mudou uma mensagem? Altere `protocol/` primeiro, depois o Rust e o Java.
- Toda mensagem tem `type` e `version`. Ignore tipos desconhecidos sem travar.

## Dependências

- Nada novo sem dizer o motivo e a licença.
- Antes de incluir o mod de outra pessoa, confirme que a licença permite.
- Confirme versões na documentação oficial. Não confie na memória.

## Como trabalhar

1. Leia só os arquivos necessários para a tarefa.
2. Se mexer em mais de 3 arquivos, mostre um plano curto antes.
3. Faça só o que foi pedido. Melhoria extra vira sugestão no fim.
4. Não reescreva arquivo inteiro para mudar um trecho.
5. Falhou 2 vezes do mesmo jeito? Pare e explique o que tentou.
6. Não crie subagente sem pedido.
7. Commit, push e exclusão de arquivos só com autorização.

## Antes de terminar

- Rust: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test -p <crate alterado>`
- Interface: `npm run check` em `apps/launcher`
- Mod: `./gradlew build` em `mod/`

Nunca diga que passou sem ter rodado. Termine com: o que mudou, como testar, o que ficou pendente.

## Commits

Formato `tipo(área): resumo`, por exemplo `feat(mod): add cps counter`.
Tipos: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `chore`.
