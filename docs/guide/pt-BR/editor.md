---
id: editor
title: O editor
group: editing
place: videos/edit
tour: editor
---

# O editor

É no editor que as cenas e a narração viram um corte: você apara, mixa o som, legenda e enquadra, e depois manda para o render. Ele abre sobre a janela inteira a partir da etapa [Edição](bardo:go/videos/edit) de um projeto, quando as cenas estão planejadas e narradas, e **Vídeos**, no canto superior esquerdo, leva você de volta. O corte se salva sozinho a cada edição. [Mostre o editor para mim](bardo:tour/editor), ou [a parte 2 do tour](bardo:tour/editor-more) para a mixagem, as legendas, o enquadramento, o movimento nas imagens, os clipes interpretados, as pontes de IA e as sugestões de corte.

F1 abre este guia sobre o editor, e **Voltar ao editor** devolve você a ele como estava. Esc fecha um tour; o botão **Tour do editor** na barra de cima (Shift+F1) volta ao passo em que ele fechou.

<a id="preview"></a>
## Prévia e reprodução

A prévia, no meio, toca o corte a partir de cópias leves das suas imagens, clipes e narração (**Cópia leve**), então começa na hora; o render usa os arquivos completos. O Bardo gera essas cópias em segundo plano quando o editor abre; dá para editar enquanto isso, e a prévia toca quando elas ficam prontas. **Espaço** toca e pausa, **←** e **→** andam um quadro, e **Home** e **End** vão para o início e o fim.

Um clipe cujo arquivo sumiu, ou cuja cópia falhou, aparece em vermelho com o motivo acima da linha do tempo; **Fazer a cópia de novo** gera a cópia outra vez.

<a id="timeline"></a>
## Linha do tempo e faixas

O corte corre da esquerda para a direita em cinco faixas:

| Faixa | Guarda |
| --- | --- |
| CC | As legendas, seguindo as palavras da narração |
| V1 | O vídeo: um clipe por cena, mais os vídeos que você adicionar |
| A1 | A narração, com a forma de onda e as palavras |
| A2 | A música |
| A3 | Os efeitos sonoros |

Clique na linha do tempo para mover o cursor de reprodução, e clique num item para selecioná-lo: o cursor vai até ele e o inspetor, à direita, mostra as propriedades. **Esc** limpa a seleção. Pelo teclado, **Ctrl+←** e **Ctrl+→** selecionam o item anterior ou o seguinte da faixa, e **↑** e **↓** vão para a faixa de cima ou de baixo; **Tab** chega aos botões e aos painéis ([todas as teclas](shortcuts.md#editor)). Ctrl e a roda do mouse dão zoom, ou use − e + no fim da barra de ferramentas: o cursor de reprodução fica no mesmo lugar da tela.

As cinco faixas dividem a altura da linha do tempo, então todas ficam à vista. Para faixas mais altas, arraste para cima a borda de cima da linha do tempo; um clique duplo nela volta à altura de sempre. Com o anel nessa borda, ↑ e ↓ fazem o mesmo e Enter volta. Em uma janela estreita, as últimas ferramentas da barra ficam em **⋯**.

Sem nada selecionado, o painel da direita trata do corte inteiro: a duração, os trechos citados e outras verificações quando há, o [acabamento](#finish) e o estilo das [legendas](#captions).

O painel à esquerda lista as **Cenas** do projeto (clique numa para ir ao clipe dela; uma cena ainda sem imagem diz **A compor** ou **Sem clipe**) e a **Mídia**: **Importar arquivos…** traz arquivos de vídeo e áudio do seu computador, e os botões de cada arquivo o colocam numa faixa, no cursor de reprodução. A música gerada na etapa Roteiro aparece aqui depois que você a usa ([Música a partir do prompt](script.md#generated-music); enquanto a faixa de música está vazia, **Ir para a música**, nela, leva você até lá), assim como cada clipe interpretado que você usa na etapa Captura ([Usar um clipe interpretado](capture.md#use)), cujo **Pôr no corte** o coloca em sincronia com a tomada ([Clipes interpretados](#performed)). **Abrir o mapa**, embaixo de um arquivo de vídeo, acha um trecho dele pela leitura ([Mapa da gravação](#footage-map)). A filmagem que você comenta tem **Escolher um trecho citado…** no lugar ([Trechos citados](#excerpts)). A terceira aba, **Texto e ritmo**, guarda o [texto de abertura na tela](#opening-text).

<a id="cuts"></a>
## Cortar

- **Dividir (S)** corta o item selecionado no cursor de reprodução, ou o clipe sob o cursor quando nada está selecionado.
- **Aparar**: arraste qualquer ponta de um item, ou aperte **[** ou **]** para levar o início ou o fim até o cursor.
- **Reordenar**: arraste um clipe para entre outros dois, ou use **Alt+←** e **Alt+→**. Nas faixas de áudio, as mesmas teclas movem o trecho selecionado um quadro. Mover o clipe de um [personagem do seu Mundo](scenes.md#composed-character) para longe da narração dele deixa a boca fora de sincronia: o inspetor avisa **A boca não acompanha a voz aqui** até os dois se alinharem de novo.
- **Delete** (ou **Remover do corte**, no inspetor) tira a seleção do corte.

A faixa de vídeo fecha os vãos: aparar ou remover um clipe move os clipes seguintes. Os trechos de áudio se movem livremente e param nos vizinhos, e remover um deixa silêncio.

<a id="transitions"></a>
## Transições

Um corte vai direto de um clipe para o seguinte. Uma transição mistura os dois por um instante em volta do corte:

| Transição | O que faz |
| --- | --- |
| Fusão | O próximo clipe aparece aos poucos sobre o anterior |
| Pelo preto, Pelo branco | Desce para o preto (ou sobe para o branco) e entra no próximo clipe |
| Cortina ← → | Uma borda atravessa a tela e revela o próximo clipe |
| Deslizar ← → ↑ ↓ | O próximo clipe empurra o anterior para fora do quadro |
| Zoom | O clipe anterior se aproxima e dá lugar ao próximo |

**Transição (T)**, na barra de ferramentas, põe a transição padrão do canal (definida no [canal](channels.md#defaults)) no corte mais perto do cursor e seleciona o clipe depois dele; um corte que já tem transição fica com ela. Com um clipe selecionado, a **Transição de entrada** do inspetor escolhe como a imagem entra nele: **Corte** ou uma das transições, a **Duração** (de 0,1 a 2 s) e **Usar em todos os cortes** para aplicar a mesma escolha em todos. A transição aparece em V1 como uma faixa sobre o corte; clique nela para selecionar o clipe em que ela entra.

A transição fica centrada no corte: o clipe anterior continua por metade dela e o seguinte começa metade dela antes. O corte não sai do lugar, então o vídeo continua com a mesma duração e sincronizado com a narração. Onde o arquivo de um clipe não tem imagem além da borda, o quadro da borda fica parado durante essa metade. Uma transição nunca dura mais que os clipes vizinhos: ao lado de um clipe curto ela toca mais curta, e o inspetor diz por quanto tempo. O primeiro clipe abre o vídeo e não tem transição de entrada. Dividir um clipe deixa um corte simples entre as metades, e a transição acompanha o clipe quando você reordena.

A prévia e o render desenham as transições do mesmo jeito. Quando dois clipes pulam de um lugar para outro e uma transição ainda parece um salto, peça uma [ponte de IA](#bridge) sobre o corte.

<a id="bridge"></a>
## Ponte de IA sobre um corte

Quando dois clipes mostram o mesmo assunto em lugares muito diferentes, até uma transição parece um salto. Uma **ponte de IA** pede a um modelo de vídeo um clipe curto que começa no último quadro antes do corte e termina no primeiro quadro depois dele, para a imagem ir de um ao outro.

Selecione o clipe depois do corte e clique em **Suavizar com IA** na seção **Ponte de IA** do inspetor. Escolha um **Modelo** (só aparecem modelos que conseguem terminar um clipe num quadro dado: Kling, e Higgsfield com a chave de API ou o plano; um modelo oferecido pelos dois diz de quem é), uma **Duração** em segundos inteiros e, se quiser, um **Recado para o modelo**, como "uma panorâmica lenta pela sala". O preço aparece antes de pedir, pela [tabela de preços](costs.md); acima de um orçamento ou do teto do vídeo, o Bardo pergunta antes. **Fazer ponte** envia uma única vez, como uma tarefa que você acompanha em **Tarefas**, e é cobrada como *clipe de ponte* só quando o provedor aceita.

Um recado que você digita e não envia fica guardado com o corte dele: abrir outro corte, outro vídeo ou fechar o Bardo não o perde. A **Ponte de IA** do clipe diz que ele está lá, e **Suavizar com IA** abre com ele no campo, então uma ponte nunca começa com um recado que você não vê. **Cancelar** o descarta. Se o corte deixa de existir, um aviso sobre a linha do tempo mostra o recado, um de cada vez, para **Copiar** ou **Descartar**.

A ponte vai sobre o corte, metade da duração de cada lado, substituindo esse tanto do clipe anterior e do seguinte. Ela nunca soma tempo, então a narração, as legendas e a música continuam sincronizadas. Uma duração que deixaria um dos clipes sem nenhum quadro próprio não é oferecida; quando nenhuma cabe, o painel diz que os clipes em volta do corte são curtos demais.

Enquanto é feita, e depois de pronta, a ponte espera na V1 como uma faixa sobre o corte, e nada no corte muda. **Prévia no corte** a toca no lugar, a partir de um segundo antes; **Usar** a coloca sobre o corte numa edição que o **Ctrl+Z** desfaz, e ela entra na aba **Mídia** como ponte de IA; **Descartar** a remove. Uma ponte que o provedor não fez diz isso: **Tentar de novo** pede outra vez, e a que falhou não custa nada. Uma ponte ainda sendo feita é cancelada em **Tarefas**. Se os clipes em volta do corte mudarem depois do pedido (um corte, uma mudança de lugar, um clipe novo), a ponte deixa de caber e só pode ser descartada; descartar uma ainda sendo feita a cancela. Onde a [revisão dos clipes](ai-reviews.md#clips) está ligada, uma ponte é olhada como um clipe, pelo preço dito ao lado do dela, e as notas ficam embaixo dela enquanto espera. Cada corte leva uma ponte, e uma ponte que entraria numa vizinha é recusada.

Uma ponte cujo corte encosta em mídia encontrada (uma [cena encontrada](scenes.md#found), uma filmagem encontrada no corte ou um clipe feito a partir dela) começa ou termina no quadro dessa mídia, então só é oferecida quando a mídia pode ir a um modelo de vídeo: a licença permite alterações, e a revisão de mídia a leu sem aviso de pessoa identificável ou menor; uma importação declarada que não seja sua nunca vai. Senão, o painel diz por quê e não oferece modelo, e uma ponte já pedida é conferida de novo antes de os quadros serem enviados. **Usar** dá à ponte o crédito de obra adaptada dessa mídia, e ela conta como [material de terceiros](#reuse).

<a id="reuse"></a>
## Material de terceiros

Quando o corte mostra mídia encontrada, clipes feitos a partir dela ou [importações declaradas](dossier.md#declared-imports) que não são suas, a Edição, a [revisão do render](render.md), a [revisão do envio](uploading.md) e a [revisão da exportação](exporting.md) mostram a parte do tempo de imagem do corte que eles ocupam: **Material de terceiros: N% da imagem**. Acima do limite em [Configurações › Checagens](checks-settings.md#reuse-threshold) (40% se você não mudar), a linha vira um aviso, cuja marca de informação (nas revisões, um aviso por extenso) diz que a política de conteúdo reutilizado do YouTube e a de conteúdo inautêntico, e a regra do TikTok sobre conteúdo não original no Para Você, pesam quanto de um vídeo é material de terceiros. A sua narração, a sua edição e a variedade entre os seus vídeos são o que os faz seus. O aviso nunca bloqueia nada.

<a id="footage-map"></a>
## Mapa da gravação

Achar os 20 segundos que importam em 40 minutos de gravação é mais rápido lendo do que arrastando o cursor. Cada arquivo de vídeo da aba **Mídia** que você importou, e cada [importação declarada](dossier.md#declared-imports), tem um **mapa da gravação**: o arquivo como uma lista de **momentos**, cada um com o tempo, uma imagem e o que é dito nele. Um momento novo começa em cada corte de câmera e em cada nova passagem de fala. Selecione **Abrir o mapa** embaixo do arquivo; o mapa ocupa o lugar da prévia e do inspetor até você selecionar **Fechar o mapa** ou apertar **Esc**.

Uma narração tirada da sua própria [gravação](capture.md) mostra essa gravação no alto da aba, como **Sua gravação**. **Trazer para a mídia** faz dela uma gravação do vídeo, com um mapa como as outras.

**Quanto custa.** Abrir o mapa, reproduzir o arquivo e marcar um trecho não custam nada e não enviam nada. A leitura tem duas opções:

- **Ler falas e cortes de câmera** envia o som do arquivo ao provedor escolhido em [Transcrição](ai-providers.md#transcription) e acha os cortes de câmera no seu computador. O botão diz o preço, e acima de um orçamento o Bardo pergunta antes. A imagem nunca é enviada.
- **Só achar os cortes de câmera, grátis** roda no seu computador e não envia nada. Um arquivo sem som só tem esta. Dá para ler as falas depois.

A leitura é uma tarefa que você acompanha em [Tarefas](jobs.md). Ela anda em partes, guardadas assim que ficam prontas, então parar, fechar o Bardo ou uma falha nunca paga a mesma parte duas vezes. O que foi lido fica guardado com o arquivo: está lá quando você abre o Bardo de novo, serve ao mesmo arquivo em outro vídeo ou em [Cortes](highlights.md#reading), vai junto no pacote do vídeo e sai quando nada mais usa o arquivo. Se você colocar outro arquivo no lugar dele, o mapa percebe ao abrir e começa sem leitura.

**Achar e marcar.** Digite palavras no campo de busca para percorrer os lugares em que elas são ditas. Depois marque um trecho de um destes três jeitos:

- Clique na imagem de um momento; com **Shift**, clique em outra para ir até ela.
- Arraste sobre as palavras, para pegar só elas. Clicar em uma palavra reproduz a partir dela.
- Reproduza o arquivo e clique em **O trecho começa aqui** e **O trecho termina aqui**, ao lado do tempo, ou aperte **I** e **O**. Funciona sem nada lido.

**Pôr no corte** coloca o trecho na faixa de vídeo, com o começo e o fim já aparados, na emenda mais perto do cursor de reprodução, e o próximo que você puser entra depois dele. Lá a imagem toca sem o som dela, como qualquer gravação no corte. **Ctrl+Z** o tira de novo. Como com qualquer clipe que você adiciona, os clipes depois dele tocam mais tarde e a duração do corte segue a faixa de vídeo, enquanto a narração, as legendas e a música ficam onde estavam; num corte, cada clipe leva a voz e as legendas dele, e só a música fica. Um aviso acima da linha do tempo diz isso.

O mapa não muda nada no que pode entrar num vídeo: ele lê os seus arquivos e as importações que você declarou. Mídia [encontrada](scenes.md#found) num acervo e clipes feitos por um modelo não têm mapa.

<a id="excerpts"></a>
## Trechos citados

Um vídeo que critica um filme ou desmonta uma propaganda precisa mostrá-los. A filmagem que você declarou como [Comentário ou crítica](dossier.md#basis) entra no corte em **trechos citados**: pedaços que a sua narração comenta, cada um com as frases que o comentam e para que ele serve. O Bardo nunca propõe um, nunca põe um sozinho e nunca diz se um uso é permitido.

**Escolha um.** Embaixo do arquivo, em **Mídia**, clique em **Escolher um trecho citado…** (o mesmo botão fica embaixo do arquivo na aba Mídia do dossiê). O [mapa](#footage-map) dele abre. Marque um trecho por momentos, por palavras ou com dois pontos no player; dois pontos não precisam de nada lido, então nada é enviado nem pago. O mapa diz quanto o trecho dura e quanto ele é do arquivo, e se isso passa de um dos seus limites. Depois escolha como ele entra, no cursor de reprodução:

- **Sobre a voz** cobre as imagens pelo tempo dele. A voz e tudo o que vem depois ficam onde estão.
- **Em uma pausa** para a voz para ele passar, no fim da frase mais perto do cursor. Tudo o que vem depois é adiado pela duração dele; a música que já está tocando continua.

Um posto sobre a voz pode cobrir outro trecho citado: o Bardo diz quantos, e **Ctrl+Z** os traz de volta. O arquivo inteiro nunca entra no corte em um clique só.

**O som dele.** Um trecho citado em uma pausa toca o próprio som, e um sobre a voz não toca, então duas pessoas nunca falam ao mesmo tempo sem você pedir. Selecione um clipe dele para ligar ou desligar **Tocar o som dele** e ajustar o **Volume** dele em relação aos outros. O som é do clipe: o que você divide, apara, move ou desfaz muda os dois. A música abaixa para ele, e a voz não. Um arquivo sem som avisa que não tem. Enquanto algum toca o próprio som, o cabeçalho da faixa de vídeo (V1) mostra o volume de todos, o **M** dali silencia todos, e um clique nele abre a lista, com os mesmos **Volume** e **Mudo**. Ligar ou desligar um som pede um novo render. Trechos citados não ganham legendas.

**Diga para que ele serve.** Um formulário abre quando você o põe no corte, e fica no inspetor sempre que um clipe dele está selecionado. Marque as **frases que o comentam**: as ouvidas sobre ele, e logo antes e depois, vêm primeiro, e o Bardo não marca nenhuma. Depois escolha uma **finalidade** e, se quiser, diga com as suas palavras. Dá para deixar as duas para depois. Elas não fazem parte do corte, então mudá-las não pede um novo render. Em uma narração nova, a marca segue as palavras; quando as palavras somem, o formulário as mostra e pede outra frase.

**No corte** ele é um clipe como os outros: divida, apare, mova. Enquanto nenhuma voz toca embaixo de um, aparar ou apagar move tudo o que vem depois em todas as faixas, então a pausa continua do tamanho dele. **Tirar do corte** tira todos os clipes dele de uma vez: a imagem ao lado preenche o tempo, ou a pausa se fecha. Um trecho citado sobrevive ao corte: depois de uma narração nova ou de um novo plano de cenas, ele espera na lista, em **Fora do corte**, e **Pôr de volta no corte** o coloca onde começa a primeira das frases dele. **Remover** o esquece.

**A linha acima da linha do tempo** diz quantos trechos citados o corte mostra, de quantas obras, o tempo deles, a parte do vídeo e o **comentário**: o tempo em que a sua narração fala sobre eles ou a até 10 segundos deles. **Ver a lista** mostra cada um com a imagem, os tempos, a parte do arquivo, a finalidade, as frases e os avisos. As revisões do [render](render.md), do [envio](uploading.md) e da [exportação](exporting.md) dizem o mesmo, com o nome dos quatro primeiros trechos que têm avisos.

**Os avisos** dizem o que acontece: nenhuma frase o comenta, a frase dele mudou, a finalidade não foi informada, ele passa de 15 segundos, mais de 10% do arquivo é mostrado, ou o comentário é mais curto que os trechos juntos. Os números são a regra prática do Bardo, de nenhuma rede e de nenhuma lei, e você pode mudá-los ou desligá-los em [Configurações › Checagens](checks-settings.md#excerpts). Eles não bloqueiam nada.

**O que o YouTube diz** (lido em 25 de dezembro de 2026):

- Sobre [uso aceitável](https://support.google.com/youtube/answer/9783148?hl=pt-BR): os tribunais decidem caso a caso, e o YouTube não pode decidir. Dar crédito ao dono, ou escrever que não há intenção de violar direitos, não torna um uso aceitável por si só. Trechos pequenos têm mais chance que os grandes, mas não quando são o coração da obra.
- Sobre [conteúdo reutilizado](https://support.google.com/youtube/answer/1311392?hl=pt-BR): essa política é separada dos direitos autorais e vale mesmo com permissão. Ela aceita clipes usados em uma análise crítica, e quer que o público veja uma diferença significativa em relação ao original.

<a id="excerpts-record"></a>
## O registro dos trechos citados

A pasta de cada rede na [exportação](exporting.md) recebe um `excerpts.txt`: cada trecho citado que o arquivo mostra, com os tempos no vídeo e no arquivo, a obra, o crédito, a sua declaração, a finalidade e as frases. **Salvar o registro…**, nos [Créditos](uploading.md#credits) da rede, grava o mesmo arquivo para um vídeo que você envia. Ele é para você, e não é enviado a lugar nenhum.

<a id="pacing"></a>
## Checagem de ritmo

O Bardo procura os trechos do corte em que a imagem fica igual por tempo demais. Quando há algum, uma linha acima da linha do tempo diz quantos são e quanto dura o mais longo. **Ver quais** lista os trechos no inspetor, que é onde eles ficam sempre que nada está selecionado: cada um mostra quando começa e quanto dura, e um clique leva o cursor de reprodução até lá. Uma lista longa começa com os oito primeiros, e **Mostrar todos** traz o resto. A [revisão do render](render.md#gates) também os lista, e um clique ali abre o editor naquele trecho.

- **O que muda a imagem**: um corte para outra imagem, um clipe enquanto toca, [movimento numa imagem fixa](#motion), uma transição e um elemento de uma [cena composta](scenes.md#composed) entrando. Uma imagem fixa dividida em duas, sem nada diferente entre as metades, é um trecho só, e um clipe que acabou segura o último quadro.
- **O limite**: 5 segundos em um Short e 10 em um vídeo longo, até você mudar em [Configurações › Checagens](checks-settings.md#pacing). Com um [estilo aprendido](styles.md) em uso cujos arquivos de referência foram medidos, o limite é a mediana dos planos desses arquivos, entre 2 e 30 segundos, a não ser que você tenha desligado o **Ritmo** do estilo no vídeo.
- **O que fica de fora**: uma cena sem mídia, que tem o próprio aviso, e os cartões finais, que ficam parados para serem lidos.

Um trecho some quando você corta para outra imagem, dá movimento à imagem fixa ou a apara. Um trecho longo também pode ser o que a cena pede: a checagem é a regra prática do Bardo e nunca bloqueia nada. Ela roda neste computador e não custa nada.

<a id="snapping"></a>
## Encaixar nas palavras

Com **Encaixar nas palavras** ligado, cortes, aparas e bordas de legenda caem entre as palavras da narração quando chegam perto, então um corte nunca come uma palavra; uma linha fina marca a palavra enquanto você arrasta. Segure **Alt** enquanto arrasta para posicionar livremente, ou desligue a chave.

<a id="retention"></a>
## Retenção sobre o corte

Quando o vídeo do projeto está no YouTube, a conta do YouTube do canal está conectada em [Contas](bardo:go/accounts) e uma [sincronização de métricas](performance-metrics.md#sync) já leu a retenção do público (o YouTube a informa 2 a 3 dias depois de o vídeo subir), **Retenção** na barra da linha do tempo desenha a curva numa faixa abaixo da régua, nos tempos do próprio corte. As quedas mais íngremes, onde o público sai pelo menos duas vezes mais rápido que a média daquele vídeo, ficam sombreadas e numeradas, no máximo as cinco maiores. A lista de quedas toma o lugar do inspetor: cada uma mostra o tempo, quanto do público sai ali, a cena exibida e a frase falada. Clique numa queda, na faixa ou na lista, para levar o cursor de reprodução até ela. Ligar **Retenção** esconde as sugestões de corte, e vice-versa. Enquanto o projeto não tem uma curva, **Retenção** fica acinzentado; passe o mouse sobre ele para ver o motivo.

A curva só se alinha com o corte enquanto ele toca como tocava quando o vídeo foi renderizado para o YouTube. Mixagem, legendas, enquadramento e movimento nas imagens fixas não mudam isso; uma apara, um movimento ou uma nova narração mudam. Aí a faixa fica vazia e a lista diz que o corte mudou, com o tempo de cada queda no vídeo publicado. Desfaça até voltar ao corte renderizado e a curva se alinha de novo. Nada das quedas fica guardado: elas são calculadas a partir da curva a cada vez.

<a id="undo"></a>
## Desfazer e refazer

Toda edição, inclusive de transições, mixagem, legendas, enquadramento e movimento, se desfaz com **Ctrl+Z** e se refaz com **Ctrl+Y** (ou **Ctrl+Shift+Z**), ou pelas setas no topo. O histórico vale enquanto o editor está aberto. Se as cenas ou a narração mudarem depois que você editou, o editor avisa e o corte recomeça do corte bruto.

<a id="mix"></a>
## A mixagem

Clique no cabeçalho de uma faixa de áudio para escolhê-la: o inspetor mostra o **Volume** (de −30 a +12 dB), **Mudo** e **Solo**. **M** e **S** no cabeçalho fazem o mesmo. Uma faixa que não vai tocar, muda ou deixada de fora pelo solo de outra, fica com o nome apagado. O som dos seus [trechos citados](#excerpts) tem o volume e o **M** dele na faixa de vídeo (V1), e o solo de outra faixa também o silencia; a V1 diz então **Trechos mudos**.

Selecione um trecho de áudio para ajustar os **Fades**: entrada gradual no início e saída gradual no fim, desenhadas como rampas sobre o trecho.

<a id="ducking"></a>
## Atenuação

**Atenuar música sob a narração** abaixa a música enquanto a narração fala e a devolve nas pausas, seguindo as palavras. Ela faz o mesmo sob um [trecho citado](#excerpts) que toca o próprio som. Escolha a faixa de música (A2) para definir **Atenuar em**, de 1 a 30 dB; o cabeçalho da faixa mostra a profundidade enquanto a atenuação está ligada.

<a id="captions"></a>
## Legendas

As legendas são feitas das palavras da narração e ficam na faixa CC. Selecione uma para editá-la no inspetor:

- **Texto**: Enter aplica; o tempo de exibição não muda.
- **Entrada** e **Saída**: arraste a legenda, ou qualquer ponta dela, na faixa; as bordas encaixam nas palavras.
- **Estilo**: escolha um dos estilos de legenda. O estilo vale para todas as legendas do projeto, então você também pode escolhê-lo sem nada selecionado. Num vídeo 9:16, todos os estilos ficam a cerca de um quarto da altura, acima do que TikTok, Reels e Shorts escrevem embaixo; em 16:9, só as maiúsculas grandes não ficam perto da borda de baixo.
- **Palavra falada**: a cor em que acende a palavra sendo dita, enquanto o resto da linha fica branco, como na maioria dos Shorts; **Desligado** mostra cada linha na cor do próprio estilo. Só a cor muda, então a linha nunca se mexe nem quebra diferente. Cada palavra acende quando o narrador começa a dizê-la. Se você reescrever uma legenda com mais ou menos palavras do que as faladas, o tempo dela é dividido entre as novas palavras pelo tamanho de cada uma; corrigir uma palavra mantém o tempo. Vale para todas as legendas do projeto.

Um corte com [legendas em outro idioma](highlight.md#languages) tem um segundo campo, o da tradução, e a escolha do que aparece. Corrigir o que é dito não muda a tradução, até você traduzir aquela frase de novo. Enquanto a frase de abertura aparece no outro idioma, a aba **Texto e ritmo** também tem um campo para ela.

**Remover do corte** tira uma legenda.

**Mostrar legendas** liga ou desliga todas na prévia e no render; a [etapa Render](render.md#review) avisa quando estão desligadas.

O [cartão final](scenes.md#end-card) de um anúncio já diz a chamada para ação: nenhuma legenda aparece enquanto ele está na tela, na prévia ou no render. Um corte novo de anúncio termina 1,5 segundo depois da última palavra, com o cartão na tela por pelo menos 2,5 segundos, e a música gerada é feita longa o bastante para continuar por baixo dele.

<a id="opening-text"></a>
## Texto de abertura na tela

Muita gente assiste a um Short sem som e decide nos primeiros segundos. **Texto e ritmo**, ao lado de **Cenas** e **Mídia**, põe uma frase sobre a imagem nessa hora:

- **Frase de abertura na tela**: **Não**, **Primeiros 3 segundos** ou **O tempo todo**.
- **O que ela diz**: a frase, com no máximo 90 caracteres. Saia do campo para aplicar. Uma mais longa é encurtada para as frases que cabem, ou para as primeiras palavras.

Um Short novo já começa com ela ligada por 3 segundos, com a primeira frase da [ideia](themes-ranking.md) dele, encurtada para caber. Ela começa desligada em um vídeo longo, em um cuja ideia não tem primeira frase, em um que tem nos primeiros 3 segundos uma cena [composta](scenes.md#composed) ou [livre](scenes.md#custom), que já traz texto, e em todo vídeo que você já tinha: ligue, ou escreva uma frase, e ela aparece. Ligar, desligar ou mudar a frase é um passo só de [Desfazer](#undo) e não custa nada.

A frase fica perto do alto, abaixo do que as redes escrevem ali e bem acima das legendas, em qualquer estilo. Quando ela só repete a primeira legenda, palavra por palavra, a aba avisa: o mesmo texto apareceria duas vezes ao mesmo tempo. Avisa também quando uma cena embaixo da frase tem texto próprio. A sua lista de [palavras cobertas](highlights.md#touches) também vale para ela, e a aba mostra como ela fica na tela; as legendas de um vídeo narrado nunca são cobertas.

Uma [versão em outro idioma](script.md#versions) recebe a frase adaptada junto com o roteiro, no mesmo pedido, quando as cenas dela são posicionadas. Uma versão feita sem essa adaptação começa com ela desligada. Um anúncio tem os próprios textos na tela e não tem frase de abertura; um corte tem mais opções nesta aba ([Texto e ritmo](highlights.md#touches)).

<a id="framing"></a>
## Enquadramento: 16:9 ou 9:16

A chave sobre a prévia define o formato do quadro do corte: 16:9 (horizontal) ou 9:16 (vertical). Um corte novo começa no formato do [vídeo](projects.md#format): 9:16 para um Short, 16:9 para um vídeo longo. Trocar é uma edição que dá para desfazer.

No 9:16, um clipe cuja imagem é 16:9 é recortado dela. Selecione um clipe e deixe o cursor de reprodução nele: a prévia mostra a imagem inteira, escurecida fora da janela 9:16. Arraste a janela para escolher o que fica à vista, ou use o **Enquadramento** do inspetor: **Ajustar** mostra a imagem inteira com faixas em cima e embaixo, **Sobre desfoque** põe um desfoque da imagem no lugar das faixas, **Preencher** recorta no centro, e mover a janela deixa **Personalizado**. Um render 9:16 para uma rede também passa pela janela de recorte de cada clipe; um render 16:9 mostra cada imagem inteira, uma em pé com faixas nas laterais.

<a id="who-speaks"></a>
## Quem fala

Um [corte de vídeo longo](highlight.md) começa em **Quem fala**: em cada plano, a janela fica na pessoa que está falando e desliza atrás dela se ela se mexe. Um plano, aqui, é um trecho com uma janela só: outro começa onde a imagem muda, ou onde outra pessoa passa a falar.

Selecione o clipe e deixe o cursor de reprodução nele. A prévia mostra a imagem inteira, com um contorno numerado em cada rosto, e toca o vídeo vertical quando você reproduz. No inspetor, as setas vão de um plano ao outro, e cada plano aceita:

- **Automático**: quem está falando. Quando ninguém é visto falando, o maior rosto.
- **Pessoa 1**, **Pessoa 2** e assim por diante, da esquerda para a direita. Clicar em um rosto na prévia faz o mesmo.
- **No centro**.
- Um lugar seu: arraste a janela, ou use − e +.

A mudança vale só para aquele plano e se desfaz como qualquer edição. **Ajustar** e **Sobre desfoque** valem para o clipe inteiro; [divida o clipe](#cuts) para usar em uma parte.

<a id="two-windows"></a>
## Duas janelas em um plano

**Layout do plano** diz quantas janelas ele tem:

- **Uma janela** é a descrita em [Quem fala](#who-speaks).
- **Duas pessoas** põe uma pessoa em cima da outra.
- **Tela e câmera** é para uma live ou uma aula: a câmera em cima, a tela embaixo.

Em **Layout do plano** aparece a sugestão do Bardo, quando ela não é o que o plano tem. Com duas janelas, a prévia mostra a imagem inteira com as duas sobre ela e, ao lado, o quadro que elas formam. Arraste uma janela para movê-la. No inspetor:

- **Altura da janela de cima** define como o quadro se divide, e **Trocar as duas de lugar** inverte as posições.
- **Em cima** e **Embaixo** dizem o que cada uma mostra: uma pessoa, a câmera, a tela, ou a **Imagem inteira** sobre um desfoque dela. **Zoom** aproxima ou afasta a janela, e as duas posições logo abaixo a movem com − e +, sem arrastar.
- Quando o Bardo não achou a câmera, a janela começa em volta do menor rosto. Arraste-a até a câmera e acerte o tamanho uma vez: ela fica ali o plano todo.

As legendas ficam na linha entre as duas janelas, longe dos rostos, e o crédito e a frase de abertura ficam junto delas. Para ter duas janelas onde couber, ligue em [Texto e ritmo](highlights.md#framing).

<a id="finish"></a>
## Acabamento

O acabamento trata cada imagem do corte do mesmo jeito, desenhada, encontrada, importada ou atuada, para que imagens de origens diferentes pareçam um só vídeo. Vale na prévia e em todo render. O botão com a paleta sobre a prévia mostra o nome do acabamento do corte; ao clicar, a seleção é limpa e o inspetor lista os seis para escolher, com o que o atual faz. Trocar é uma edição que dá para desfazer. Um corte novo usa o [acabamento do canal](channels.md#finish); os canais começam com **Nenhum**, e os cortes feitos antes dos acabamentos ficam com **Nenhum**.

Todo acabamento menos **Nenhum** primeiro **padroniza** cada clipe: desentrelaça quando a origem é entrelaçada, deixa os pixels quadrados e então escala e recorta para o quadro conforme o [enquadramento](#framing), nos 30 quadros por segundo do corte. O tratamento de cor vem depois, sobre a imagem já enquadrada.

| Acabamento | O que faz | Filtros (FFmpeg) |
|---|---|---|
| **Nenhum** | Toca cada imagem como é, como os cortes antes dos acabamentos. | nenhum |
| **Neutro** | Só padroniza: desentrelaça e deixa os pixels quadrados. | nenhum depois da padronização |
| **Documental** | Aumenta um pouco o contraste e põe granulação fina. | `curves` (0,25→0,23, 0,75→0,77), `noise` 7 |
| **Envelhecido** | Reduz a cor, põe granulação e uma vinheta leve, suaviza o foco. | `hue` saturação 0,6, `gblur` 0,7 num quadro de 1080 linhas (proporcional ao quadro), `noise` 10, `vignette` π/10 |
| **Cinematográfico** | Aumenta o contraste e divide tons: sombras frias, luzes quentes. | `curves` (0,25→0,21, 0,75→0,79), `colorbalance` |
| **Vívido** | Aumenta saturação e contraste. | `curves` (0,25→0,22, 0,75→0,78), `hue` saturação 1,3 |

O cartão de teste mostra cada acabamento num quadro 16:9 e num 9:16. **Neutro** fica igual a **Nenhum** nele, porque o cartão não é entrelaçado nem tem pixels não quadrados.

**Nenhum** e **Neutro**

![Nenhum: o cartão de teste como é](../images/finish-none.jpg)

**Documental**

![Documental](../images/finish-documentary.jpg)

**Envelhecido**

![Envelhecido](../images/finish-aged.jpg)

**Cinematográfico**

![Cinematográfico](../images/finish-cinematic.jpg)

**Vívido**

![Vívido](../images/finish-vivid.jpg)

Para deixar um clipe de fora, selecione-o e ligue **Manter como está** no inspetor, que aparece enquanto o acabamento trata a cor ou o clipe está mantido: esse clipe só é padronizado, como em **Neutro**. Cada pedaço de um clipe dividido mantém a chave, e dois pedaços só se juntam de novo quando os dois estão iguais. O preto depois do último clipe, o cartão final de um anúncio e o cartão de créditos nunca são tratados.

A prévia toca a partir de cópias leves, que são sempre desentrelaçadas; por isso, em **Nenhum**, um arquivo entrelaçado só mostra o serrilhado no render.

<a id="motion"></a>
## Movimento nas imagens

Uma imagem parada não precisa ficar parada. O **Movimento** dela move a vista sobre a imagem enquanto ela aparece, o efeito conhecido como Ken Burns, para um vídeo feito quase só de imagens não virar um slideshow:

| Movimento | O que faz |
| --- | --- |
| Aproximar | Da imagem inteira para perto do meio dela |
| Afastar | Do meio de volta para a imagem inteira |
| Pan ← → ↑ ↓ | Mais perto, a vista atravessa a imagem de uma borda à outra |

Selecione uma imagem e escolha o movimento dela no inspetor, ou **Nenhum** para deixá-la parada, e a **Intensidade**: **Sutil** (8% mais perto), **Média** (15%) ou **Forte** (25%). **Usar em todas as imagens** põe o movimento da imagem selecionada em todas (com **Nenhum**, tira o movimento de todas), e **Variar em todas as imagens** alterna zooms e pans na intensidade da imagem selecionada, para nenhuma imagem se mover como a anterior. Uma imagem sem movimento mostra a intensidade do canal, a que um movimento escolhido recebe. Um corte novo começa com os movimentos do canal, variados a menos que você mude no [canal](channels.md#defaults).

O movimento acontece sobre a imagem como ela está enquadrada: a janela 9:16 num corte vertical, a imagem inteira num 16:9. Onde a imagem aparece com faixas (**Ajustar** em 9:16, ou uma imagem alta em 16:9), as faixas se movem junto. Ele dura todo o tempo do clipe na tela, transições incluídas, então a imagem nunca para enquanto aparece. Dividir uma imagem dá o movimento inteiro a cada pedaço. Clipes têm movimento próprio, então o movimento vale só para imagens: uma cena que ganha um clipe guarda o movimento da imagem sem tocá-lo, e volta a tocá-lo se a cena mostrar a imagem de novo. Uma imagem que o Bardo compôs a partir de uma imagem de produto ([As cenas de um anúncio](scenes.md#ad)) aparece sempre inteira e só recebe zoom: nenhum pan nem enquadramento é oferecido para ela, e um pan aplicado a todas as imagens toca nela como um zoom de aproximação da mesma intensidade, para o produto ficar inteiro no quadro e livre das legendas. O [cartão final](scenes.md#end-card) de um anúncio fica parado, para as linhas serem lidas: ele não recebe movimento.

A prévia e o render desenham o movimento do mesmo jeito, suave a uma fração de pixel; uma imagem em movimento leva um pouco mais para renderizar do que uma parada.

<a id="motion-depth"></a>
## Movimento com profundidade

Com **Com profundidade** ligado, o que está perto na imagem se move um pouco mais do que o que está longe, e a imagem parece menos chapada. A chave fica embaixo da intensidade do movimento, em cada imagem, e vale para os seis movimentos. **Usar em todas as imagens** e **Variar em todas as imagens** levam a escolha para as outras.

- **Estilos que aguentam.** Fotos, pinturas, 3D e a maioria dos outros [estilos visuais](channels.md#style) ficam bem com profundidade. Imagens em pixel art, ilustração flat, desenho animado 2D, lousa, lápis, nanquim, mangá e quadrinhos têm linhas finas ou áreas chapadas que a profundidade pode entortar: um corte novo a deixa desligada nelas. Você ainda pode ligar em qualquer uma delas; o inspetor diz o que observar. Os dois botões a mantêm na imagem selecionada e a deixam desligada nas outras desse tipo, a menos que todas as imagens sejam desse tipo.
- **A leitura da profundidade.** Este computador lê cada imagem uma vez, com um modelo que vem com o Bardo: nada é enviado e nada é cobrado. Leva cerca de um segundo por imagem na maioria dos computadores e aparece em Tarefas como **Profundidade das imagens**. Até ficar pronta, a prévia move a imagem sem profundidade. Uma imagem nova na cena é lida de novo.
- **Quando falha.** O inspetor diz o motivo e oferece **Tentar de novo**; quando é o modelo que falta ou não rodou, e não a imagem, Tarefas também diz isso. O render tenta mais uma vez sozinho; se ainda não der para ler a profundidade, a imagem se move sem ela, e **Último render** diz quantas ficaram assim.
- **O que custa.** Tempo: uma imagem com profundidade leva cerca de 2 a 3 vezes mais para renderizar do que uma que só se move.

Uma imagem que o Bardo compôs a partir de uma imagem de produto não recebe profundidade, que entortaria o produto.

<a id="performed"></a>
## Clipes interpretados

Um [clipe interpretado](capture.md#use) traz a sua própria atuação de uma tomada, então só funciona onde o corte toca a narração dessa tomada. Na aba **Mídia**, cada um traz a sua tomada ("Tomada 2"), e **Pôr no corte** o coloca na V1 onde o corte toca o início da tomada, cobrindo o que estiver ali pelo comprimento do clipe (ou o da tomada, quando o clipe voltou mais longo). Quando o corte deixou esse trecho da narração de fora, o Bardo avisa e não coloca nada: ponha a narração de volta na A1 primeiro.

**Clipes interpretados nos cortes brutos**, no alto da aba **Mídia** quando a narração tem clipes interpretados, faz cada corte bruto tocar o clipe interpretado mais recente de cada tomada em sincronia, com as imagens das cenas entre eles. Fica ligado, a menos que você o desligue. Um corte que você editou fica como está; um corte bruto que você ainda não mexeu muda na hora.

Selecione um clipe interpretado e o inspetor diz se ele toca junto da narração: **Em sincronia com a narração**, quanto está adiantado ou atrasado (em centésimos de segundo, então um único quadro de diferença aparece), ou que a narração dele foi cortada (ponha a narração de volta na A1, ou remova o clipe). Aparar, mover ou remover um clipe antes dele o desloca. **Voltar à sincronia** alonga ou encurta o clipe anterior para trazê-lo de volta, e o clipe seguinte no sentido contrário, para o resto do corte ficar onde estava. Um clipe anterior nunca é esticado além do fim do arquivo dele; quando nada absorve a diferença, apare ou mova os clipes em volta dele à mão. Um clipe fora de sincronia também avisa na V1.

**Cobrir com a imagem de uma cena** mostra uma cena sobre parte da atuação (B-roll): escolha a **Cena** (a que está sob o cursor de reprodução, de início) e a **Duração** (0,5 a 10 s), depois **Cobrir a partir do cursor**. O cursor de reprodução precisa estar sobre o clipe selecionado, e a cobertura para onde o clipe termina, e o resto da tomada continua em sincronia depois dela. Desfazer traz a tomada de volta inteira.

Num corte 9:16, um clipe cujo modelo mantém o seu enquadramento começa com a janela de recorte no seu rosto, como ele foi achado na análise da tomada; um clipe de controle de movimento começa centralizado, como as outras filmagens. Um clipe interpretado de uma narração que o projeto não usa mais é filmagem comum: sem tomada, sem sincronia. Uma versão em outro idioma mostra as imagens das cenas onde este corte toca clipes interpretados, já que eles falam este idioma.

<a id="suggestions"></a>
## Sugestões de corte

**Sugestões de corte da IA** mostra onde um corte cairia bem. **Sugerir cortes** manda os pontos onde uma frase termina, o narrador pausa ou a cena muda para o motor de decisão (TypeSafe, com a sua chave), que pontua cada um; o botão diz quanto custa. Nada muda até você aceitar.

Cada sugestão é um marcador na régua com a nota. Clique num marcador para ver o motivo (**Fim de frase**, uma pausa, **Troca de cena**, **Mudança de assunto**), e então **Aceitar (A)** para dividir ali ou **Rejeitar (R)** para descartar; **N** vai para a próxima. Enquanto as sugestões aparecem, a lista toma o lugar do inspetor: **Aceitar todas acima de** uma nota, **Mostrar a partir de** para esconder as fracas, e **Desfazer** em qualquer linha já decidida. **Sugerir de novo** dá nota de novo aos pontos sem corte e substitui a lista.

<a id="render"></a>
## Ir para o render

**Revisar e renderizar**, no canto superior direito, fecha o editor e abre a [etapa Render](render.md) do projeto, onde o corte é verificado e renderizado para cada rede. O botão aparece quando o corte tem alguma coisa.
