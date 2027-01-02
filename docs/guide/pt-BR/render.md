---
id: render
title: Revisão e render
group: editing
place: videos/render
tour: render
---

# Revisão e render

O render transforma o corte nos arquivos que você publica ou compartilha: um por rede marcada, no preset da rede. Um arquivo nunca precisa de conta; só o [envio](uploading.md) precisa. Ele leva um tempo e substitui o último arquivo de cada rede, então a etapa [Render](bardo:go/videos/render) primeiro mostra o que vai sair e o que está no caminho, e só renderiza depois que você confirma. [Mostre a etapa para mim](bardo:tour/render).

O que um render produz e o que os **Ajustes deste vídeo** mudam são frases do menu de ajuda, atrás do **?** do cabeçalho, cada uma com **Mais no guia**. Por que o último arquivo de uma rede aparece como **Desatualizado** está numa linha embaixo desse estado.

<a id="review"></a>
## A revisão

Abrir a etapa verifica o corte e este computador: mede a mixagem e testa os codificadores de vídeo, o que leva alguns segundos. Os números no topo da etapa descrevem o corte como ele vai sair:

| Número | Diz |
| --- | --- |
| Duração | Quanto tempo o corte dura |
| Quadro do corte | 16:9 ou 9:16, como definido [no editor](editor.md#framing) |
| Loudness | O loudness integrado da mixagem, em LUFS |
| Legendas | Se as legendas aparecem; **Nenhuma** quando o corte não tem palavras para mostrar |

Um número em âmbar merece uma olhada: uma mixagem sem som, ou legendas desligadas. **Verificar de novo** roda as verificações outra vez, depois que você muda algo fora do corte.

<a id="targets"></a>
## Redes e presets

Toda rede é um destino, listado com o @, o preset, a situação e o último arquivo. Uma rede em que o canal tem [conta](bardo:go/accounts) mostra o @ dessa conta. Todas as outras, e todas as redes de um [vídeo avulso](projects.md#loose-videos), mostram **Arquivo**: o Bardo renderiza o arquivo para você baixar, mandar para alguém ou publicar por conta própria, e ele nunca é enviado pelo Bardo. Cada rede parte do próprio preset, e o do YouTube segue o [formato](projects.md#format) do projeto:

| Rede | Quadro | Tamanho | Bitrate | Duração máxima |
| --- | --- | --- | --- | --- |
| YouTube, Short | 9:16 | 1080×1920 | 12 Mbps | 3 min |
| YouTube, vídeo longo | 16:9 | 1920×1080 | 12 Mbps | 12 h |
| TikTok | 9:16 | 1080×1920 | 10 Mbps | 10 min |
| Instagram Reels | 9:16 | 1080×1920 | 10 Mbps | 15 min |
| X | 9:16 | 720×1280 | 6 Mbps | 2 min 20 s |
| Kick | 16:9 | 1920×1080 | 8 Mbps | 12 h |

Todas usam H.264 e miram −14 LUFS. O preset de uma conta (quadro, tamanho, codec, bitrate, duração máxima e loudness) muda em [Contas](bardo:go/accounts), para todos os vídeos do canal; os [ajustes deste vídeo](#settings) mudam só para um vídeo.

Marque as redes que vão renderizar. As contas que ainda não têm arquivo, ou estão desatualizadas, já vêm marcadas, e um arquivo desatualizado ou que [sumiu](#last) também; os outros arquivos não, para o render ficar nas redes para as quais o canal existe. Um vídeo sem nenhuma conta, e ainda sem nada renderizado, começa com um arquivo marcado: a primeira rede no quadro do próprio corte. A linha acima da lista conta as marcadas, **Escolhidas: 4 de 5**, e o título do inspetor diz **Incluída** numa rede marcada. Clique numa rede, ou vá até ela com ↑ e ↓ na lista, para vê-la no inspetor: o preset, o codificador que este computador vai usar (na placa de vídeo quando dá), as verificações, os ajustes deste vídeo e o último arquivo.

<a id="video"></a>
## Assistir antes

O inspetor toca o vídeo da rede escolhida ([mostrar](bardo:show/videos/render#render-video)): aperte play, clique na onda para ir a qualquer ponto, ou use o teclado na onda (Espaço toca, as setas andam 5 segundos). O título diz qual das duas coisas está tocando:

- **O vídeo como está agora**: a edição como o arquivo desta rede a traria, no formato dela, com as legendas, os créditos e o cartão de créditos. Ele toca das cópias leves que o editor usa, então nada é renderizado e nada custa dinheiro. A imagem é menor e menos nítida que a do arquivo, e o loudness ainda é ajustado no render.
- **O arquivo renderizado**: o próprio arquivo, depois de renderizado e enquanto está em dia.

**Abrir a edição** abre o editor no mesmo ponto. Quando faltam as cópias leves, o Bardo as faz antes e diz quantas estão prontas; enquanto um render está rodando, elas esperam por ele. Se você cancelar essa tarefa, **Preparar o vídeo** a começa de novo. Um trecho cujo arquivo sumiu mostra o mesmo aviso de mídia offline do editor.

<a id="settings"></a>
## Ajustes deste vídeo

Os **Ajustes deste vídeo** no inspetor mudam o quadro, o tamanho, o codec, o bitrate, a duração máxima e o loudness da rede escolhida só para este vídeo: por exemplo um arquivo 16:9 em 720p para mandar para um amigo, ou um limite maior para um arquivo que você vai publicar à mão. Cada um começa em **Padrão**, o valor da conta (ou da rede, para um arquivo); campos em branco mantêm esse valor. **Salvar ajustes** guarda os ajustes, e o último arquivo da rede fica desatualizado até você renderizar de novo. **Restaurar padrões** volta ao preset da conta ou da rede. O preset da própria conta nunca muda aqui.

<a id="gates"></a>
## O que bloqueia e o que avisa

Cada verificação vem marcada **Bloqueia** ou **Aviso**.

- **Bloqueia** deixa a rede fora do render até você corrigir: um corte mais longo do que a rede aceita, ou nenhum codificador neste computador para o codec do preset. Os dois mudam nos [ajustes deste vídeo](#settings). As outras redes renderizam mesmo assim.
- Num anúncio, uma cena do [produto em uso](scenes.md#product-check) cujo produto você não conferiu impede o vídeo inteiro de renderizar: a revisão lista essas cenas, e **Ver cena** abre a primeira. Confira cada uma ali, ou use a imagem real.
- Num anúncio, um [cartão final](scenes.md#end-card) ainda não composto com o design, a oferta do briefing e o logo atuais impede o vídeo inteiro de renderizar. **Compor agora**, ao lado da contagem, o compõe: é grátis.
- Uma cena composta (um título, um número, barras, uma lista, uma linha do tempo, uma citação ou um personagem que o próprio Bardo desenha) cujo clipe ainda não foi feito para o que ela mostra também impede o vídeo de renderizar. O Bardo faz esses clipes sozinho, de graça, no computador, sempre que uma dessas cenas muda; se algum foi interrompido ou falhou, **Compor agora** faz de novo, aqui ou em Cenas ([Cenas compostas](scenes.md#composed)). Quando um não pode ser feito porque falta uma imagem do [personagem](scenes.md#composed-character), a revisão diz qual é a cena.
- Uma [cena livre](scenes.md#custom) que ainda falta escrever ou filmar, ou cujas palavras mudaram, impede o vídeo de renderizar do mesmo jeito. Cada uma tem uma saída gratuita: voltar ao que ela era, filmar, ou manter o clipe que ela tem.
- Uma [cena 3D](scenes.md#3d) sem clipe, ou com o clipe desatualizado, também impede. Desenhe, mantenha o clipe que ela tem ou volte a cena ao que era: só desenhar precisa do Blender. Uma [escrita](scenes.md#3d-written) que ainda falta escrever espera do mesmo jeito. Uma que toca uma **versão rápida** é um aviso, com **Ver cena**.
- O que faz o vídeo inteiro esperar nunca muda as suas marcas: a linha diz isso depois da contagem, **Escolhidas: 4 de 5 · esperando 2 cenas**, e **Renderizar (n)** volta quando não há mais nada a esperar. **Compor agora (2)** diz quantas dessas cenas o Bardo faz sozinho; as outras precisam de você, e cada caso tem a sua linha.
- **Aviso** deixa renderizar como está: legendas desligadas, nenhuma música sob a narração (**Ir para a música** abre o cartão dela na etapa Roteiro; deixar muda a faixa de música vazia no [editor](editor.md) diz que o vídeo não quer nenhuma), clipes sem mídia (saem pretos), mixagem sem som, mixagem longe do loudness da rede (o render ajusta essa diferença), picos que o render precisa limitar, um vídeo de YouTube com mais de 15 minutos, que o YouTube só aceita de uma [conta verificada](https://www.youtube.com/verify), valores de cenas compostas e livres que a checagem do próprio Bardo sinalizou contra o dossiê (a revisão diz quantos), clipes em que a [boca de um personagem](scenes.md#composed-character) não acompanha a voz porque o clipe ou a narração mudou de lugar, ou trechos em que a imagem não muda por tempo demais: a [checagem de ritmo](editor.md#pacing) lista cada um, e um clique abre o editor ali. Quando o quadro do corte difere do da rede, um arquivo 9:16 passa cada clipe pela janela de recorte, e um arquivo 16:9 mostra cada imagem inteira, uma em pé com faixas nas laterais.

Uma rede cujos créditos vão num cartão ([Créditos](uploading.md#credits)) mostra **Termina num cartão de créditos (n s)** no inspetor: o arquivo termina nele, e o cartão conta no limite de duração da rede.

A situação de cada rede resume tudo: **Pronta**, **n para conferir** (avisos), **Bloqueada**, ou **Verificando** enquanto as verificações rodam.

<a id="render"></a>
## Renderizar

**Renderizar (n)** pergunta mais uma vez: quantos arquivos, que cada um substitui o último da rede, e quantos avisos ficam. **Renderizar agora** coloca uma única tarefa na fila para todos. A tarefa roda em segundo plano, com o progresso na etapa e em Tarefas, então você pode continuar trabalhando; **Cancelar** para, e **Retomar** renderiza os arquivos que faltam e mantém os prontos. O render espera enquanto uma exportação está copiando os arquivos, e a linha diz isso. Sem nada escolhido e com um arquivo renderizado do corte como ele está, **Ir para a publicação** fica no lugar do botão, até você marcar uma rede de novo.

<a id="last"></a>
## O último arquivo

Cada rede guarda o último arquivo renderizado. **Renderizado** quer dizer que ele bate com o corte e o preset de agora; **Desatualizado** quer dizer que o corte ou o preset mudou depois, um [crédito na tela](dossier.md#credits-on-screen) foi ligado ou desligado, a base de um arquivo mostrado mudou para [Comentário ou crítica](dossier.md#basis) ou deixou de ser, ou o [cartão de créditos](uploading.md#credits) em que ele termina não mostra mais os créditos que o corte pede, então o próximo render o marca de novo; **Arquivo sumiu** quer dizer que o arquivo foi movido ou apagado depois, então o próximo render também o marca de novo, e o player mostra no lugar dele o vídeo como está agora; **Não renderizado** quer dizer que ainda não há nenhum. O inspetor mostra o tamanho, o loudness (e se acertou o alvo) e o codificador, e **Mostrar na pasta** abre o arquivo. Um arquivo renderizado enquanto o Bardo [adiantava](run-ahead.md#unseen) o vídeo tem um olho ao lado de **Renderizado** e **Não visto** ao lado do nome da rede, com esta parte acima dos ajustes, até você marcar como visto ou renderizar de novo. A etapa Publicação exporta esses arquivos, e envia os que têm uma conta por trás.
