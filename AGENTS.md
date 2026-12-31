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
