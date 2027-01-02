---
id: uploading
title: Envio e agendamento
group: publishing
place: videos/publish
tour: publish
---

# Envio e agendamento

A etapa [Publicação](bardo:go/videos/publish) transforma cada arquivo renderizado num post: escreve o texto do post para cada rede e então o envia a uma conta conectada do YouTube, do Instagram Reels, do TikTok ou do X, ou o [exporta](exporting.md) para você postar à mão. Nada sai do seu computador antes de você confirmar uma revisão. [Mostre a etapa para mim](bardo:tour/publish).

O que explica uma parte da etapa (o que Publicar prepara, os capítulos, a miniatura, os créditos e **Verificar as páginas de novo**, a publicação e o que uma sincronização lê, **Antes de este anúncio sair**, **Exportar para anúncios** com os textos e as janelas) é uma frase do menu de ajuda, atrás do **?** do cabeçalho, enquanto essa parte está na tela, com **Mais no guia** embaixo. Uma linha que aparece sempre diz o que **Como será postado** acrescenta ao seu texto, o que **Desatualizado** quer dizer ao lado de um render e **Desatualizada** ao lado de uma exportação, e o que **Mostrar também no Feed** faz; o que digitar na **Capa** de um Reel ou nas **Contas de marca (opcional)** de um anúncio aparece enquanto você está no campo. Um ⓘ continua onde um clique custa dinheiro (escrever os metadados, o texto da miniatura, os capítulos, checar os textos dos posts, um post no X), onde vale a regra de uma rede (**Conteúdo para crianças**, o envio da miniatura, o rótulo de conteúdo sintético, a divulgação comercial) e ao lado da revisão do envio, porque um arquivo enviado não volta.

<a id="networks"></a>
## Um post por rede

Cada [conta de rede](network-accounts.md) do canal é uma linha, com o @, o título ou a legenda do post, o estado e a última exportação. Escolha uma linha para ver o post dela no inspetor, com [o que fazer agora](#next) primeiro. A linha acima da lista conta as redes renderizadas, exportadas e publicadas, e diz se os textos estão escritos ou editados e quanto custou escrevê-los. Marque ali as redes a exportar; o título do inspetor diz **Incluída** numa rede marcada.

Os textos começam pelo que as pessoas veem primeiro: a miniatura (uma cena do vídeo até você salvar uma, e em toda rede que não recebe miniatura), o título ou a legenda cortados mais ou menos onde um celular corta, e a conta. Ele acompanha o que você digita. Nenhuma rede publica onde corta, e isso muda com a tela, então use como guia: ponha o que importa nas primeiras palavras.

Um vídeo longo cujo post do YouTube vai sem [miniatura](#thumbnail), por não ter uma salva ou porque ela mudou depois, ou sem [capítulos](#chapters) na descrição, avisa isso junto do [próximo passo](#next) do YouTube, na linha sob as etapas enquanto outra rede está escolhida e na revisão do envio, cada aviso com um botão que leva ao cartão. Nada espera por eles, e o aviso some depois que o vídeo é publicado.

Uma rede precisa antes do arquivo da etapa [Render](render.md); até lá, a linha dela diz **Sem render**. **Pronta** quer dizer que o arquivo está lá, mostra o vídeo como está agora, e o post pode sair. **Desatualizada** quer dizer que a edição ou o preset mudou depois do render: o arquivo ainda pode ser [exportado](exporting.md#export) como está, e um envio espera um render novo. **Arquivo sumiu** quer dizer que o arquivo foi movido ou apagado: a rede não pode ser exportada nem enviada até você renderizar de novo, e **Abrir Render**, na linha sob as etapas e logo abaixo do nome da rede, leva você até lá. Enquanto um render ainda vai escrever o arquivo, a linha diz **Renderizando**.

<a id="next"></a>
## O que fazer agora

Logo abaixo do nome da rede escolhida, **Publicação** diz em que pé o post está e põe em destaque a única coisa a fazer agora ([mostrar](bardo:show/videos/publish#publish-upload)):

| A rede | O que vem em destaque | Ao lado |
| --- | --- | --- |
| Não tem arquivo, ou o arquivo sumiu ou está desatualizado | **Abrir Render** | |
| Ainda não tem textos | **Escrever metadados**, acima da lista | |
| Está pronta, com a conta conectada | **Revisar envio** | **Exportar** |
| Está pronta, sem conta conectada | **Exportar** | **Conectar a conta** |
| Está pronta, e o Bardo não envia para ela (Kick) | **Exportar** | |
| É um anúncio com itens a confirmar, publicado à mão | **Ir para os itens do anúncio** | **Exportar**, desativado até lá |
| Foi exportada e ainda não publicada | o campo do link do post, com **Marcar como publicado** | **Mostrar na pasta**, **Revisar envio** quando ele pode ir, e **Abrir Render** quando o vídeo mudou desde então |
| Tem um envio agendado, parado, com falha ou que perdeu o horário | **Mudar horário**, **Retomar**, **Tentar de novo** ou **Postar agora** | o que mais [o estado dele](#states) oferece |
| Está publicada | **Abrir publicação** | **Trocar link**, **Desvincular** |

Um envio cuja conta não está conectada começa por **Conectar a conta**; um vídeo já agendado no YouTube fica público sem ela, então ali o botão só aparece ao lado. Um post que já está no ar oferece **Enviar de novo** no lugar de **Revisar envio**. O que a rede pede que você diga sobre [conteúdo sintético](#disclosure), e a miniatura ou os capítulos que ainda faltam num post do YouTube, também aparecem ali, até o post ser enviado. Os textos vêm depois, seguidos dos capítulos e da miniatura de um vídeo longo e, por fim, do arquivo que vai sair com os créditos dele.

<a id="video"></a>
## O arquivo que vai sair

O arquivo renderizado toca abaixo dos textos do post, ao lado dos detalhes dele, dos créditos e da última exportação ([mostrar](bardo:show/videos/publish#publish-video)). Aperte play para ver e ouvir exatamente o que vai ser publicado, no formato da rede, antes de confirmar qualquer coisa. **Desatualizado** ao lado do título quer dizer que a edição mudou depois do render: o que toca continua sendo o arquivo que seria publicado. **Abrir a edição** abre o editor no mesmo ponto. Se o arquivo foi movido ou apagado, isso aparece no lugar do player: [renderize a rede de novo](render.md#last).

<a id="metadata"></a>
## Metadados e seus limites

**Escrever metadados** faz o modelo de texto escrever o post de todas as redes de uma vez, a partir do que o vídeo diz, do canal e dos [padrões de metadados](network-accounts.md#metadata) de cada conta, com o modelo de prompt Metadados do projeto. Isso roda como tarefa e o custo vai para [Custos](bardo:go/costs); **Escrever todos de novo** substitui o texto de todas as redes, e **Escrever este de novo**, sob os campos de uma rede, substitui só o dela. Os dois perguntam antes quando vão substituir algo que você escreveu, salvo ou não. Com uma rede só, há apenas **Escrever de novo**.

Edite o post de cada rede no inspetor. O do YouTube traz [três títulos](#titles) para escolher. Cada campo conta contra o limite da rede, e um post acima de um limite não pode ser exportado nem enviado até você corrigir:

| Rede | Título | Descrição ou legenda | Tags |
| --- | --- | --- | --- |
| YouTube | 100 caracteres | 5.000 caracteres | 500 caracteres no total |
| TikTok | nenhum | 2.200 caracteres | como hashtags na legenda |
| Instagram Reels | nenhum | 2.200 caracteres | até 5 hashtags na legenda |
| X | nenhum | 280 caracteres | como hashtags no post |
| Kick | 100 caracteres | nenhuma | até 10 |

O YouTube também não aceita < nem > no título nem na descrição. O rodapé da conta, os [créditos](#credits) quando vão no texto e as hashtags são adicionados do jeito que a rede os recebe, e a contagem os inclui; **Como será postado**, embaixo dos campos, mostra o resultado. **Salvar** guarda suas edições e **Reverter** volta ao que estava salvo. Edições que você deixa sem salvar [ficam com a rede delas](projects.md#unsaved); **Exportar** e o botão que confirma o envio esperam você salvar ou reverter. A linha de uma rede que tem edições assim diz **Não salvo**. Os textos da miniatura e o nome de um capítulo fazem parte do post do YouTube, então edições deles também seguram os dois. Uma revisão de envio que está aberta mostra o post como você o salvou.

<a id="titles"></a>
## Três títulos para o YouTube

Para o YouTube, o modelo de texto escreve três títulos, cada um por um caminho: o que está em jogo, a pergunta que o vídeo responde e o fato mais forte dito de forma direta. Ele sabe se o vídeo é um Short ou um vídeo longo, porque o título de um Short é lido sobre um vídeo que já está tocando, e o de um vídeo longo precisa fazer alguém escolhê-lo.

O [motor de decisão](ai-providers.md#decision-engine) lê o roteiro e escolhe o título que o seu público mais provavelmente escolheria, entre os que o vídeo cumpre. Esse vai para o campo **Título**, que continua seu para digitar. Os outros ficam embaixo, em **Outros títulos**: **Usar** põe um deles no campo, e **Salvar** o guarda. Escolher um título ou digitar o seu nunca perde os três; escrever os textos de novo os substitui. O [Adiantar](run-ahead.md) usa o título que o motor escolheu.

Sem a chave da TypeSafe, ou quando o motor não responde, o primeiro título escrito vai para o campo e nada para. A escolha faz parte do preço no botão **Escrever metadados** e custa bem menos de um centavo de dólar. [Anúncios](brief.md) e [cortes](highlights.md) recebem um título só, assim como um vídeo escrito antes disso existir.

**Testar os títulos.** O YouTube Studio, no computador, pode mostrar até três títulos de um vídeo longo a espectadores diferentes e ficar com o que traz mais tempo de exibição. Copie cada título com o botão ao lado dele, abra o vídeo no YouTube Studio e selecione o teste A/B ao lado do título. O YouTube pede que os recursos avançados estejam ativados e não testa Shorts, estreias, transmissões ao vivo agendadas, vídeos privados, nem vídeos feitos para crianças ou para público adulto; um teste leva até duas semanas, e mudar o título nesse meio-tempo o interrompe. Veja a [ajuda do YouTube](https://support.google.com/youtube/answer/16391400?hl=pt-BR). O Bardo não pode começar o teste por você: o YouTube não oferece isso a aplicativos.

<a id="thumbnail"></a>
## Miniatura

O post do YouTube de um vídeo longo tem um cartão **Miniatura** ([mostrar](bardo:show/videos/publish#publish-thumbnail)) no inspetor: a imagem que o YouTube mostra antes do vídeo tocar, em 1280 × 720. Um Short não tem, porque o YouTube tira a miniatura de um Short do próprio vídeo; uma linha diz isso, e que ele também não tem [capítulos](#chapters).

- **Escrever com o Claude** (o botão diz quem escreve o vídeo) escreve o texto da miniatura (um gancho curto que acrescenta ao título) e um prompt para o fundo, a partir do roteiro e do [modelo de prompt](templates.md) Miniatura. Ele procura no roteiro a imagem ou o fato concreto mais forte e não entrega o final. Um [corte](highlights.md) não tem roteiro, então a miniatura dele é escrita a partir do título. O botão mostra quanto a chamada custa, já com o roteiro.
- O **Texto** sai em letras grandes, com até 40 caracteres; deixe vazio para só a imagem. Escolha a **Posição do texto** (em cima ou embaixo, à esquerda, no meio ou à direita) e o **Estilo**: Forte (branco com contorno preto), Amarelo (amarelo com contorno preto) ou Faixa (branco sobre faixa escura). Cada canal tem um estilo padrão no [formulário](channels.md#defaults).
- O **Fundo** é uma faixa de imagens: as imagens das cenas do projeto, sem custo, e todos os fundos já desenhados. **Desenhar um fundo** faz o modelo de imagem do canal desenhar um a partir do **Prompt do fundo**, no [estilo visual](projects.md#style) do vídeo, depois de mostrar o custo. Ele usa o prompt como você o digitou, aplicado ou não. Desenhar de novo acrescenta à faixa e nunca troca a imagem em uso. Um prompt de fundo escrito antes da troca de estilo pode continuar citando o visual anterior: escreva-o de novo antes. Um [corte](highlights.md) não tem imagens de cena, então os fundos dele são os que você desenha.
- **Salvar miniatura** monta a imagem, em segundo plano para o Bardo continuar respondendo, e a mostra. Ele espera enquanto o texto ou o prompt está [sem salvar](projects.md#unsaved): **Aplicar** salva os dois, **Reverter** volta atrás. Mudanças depois disso a marcam como **Mudou desde que foi salva** até você salvar de novo.

Quando um botão não consegue fazer o trabalho, por falta de chave ou de prompt, ele diz o motivo logo abaixo.

A imagem salva vai junto com o envio para o YouTube (veja [a revisão](#review)) e na pasta do YouTube de uma [exportação](exporting.md#folder).

Uma miniatura feita enquanto o Bardo [adiantava](run-ahead.md#extras) o vídeo traz **Não visto** ao lado do título, com **Marcar como visto**. Mudar a miniatura também marca como visto.

<a id="chapters"></a>
## Capítulos

O cartão do YouTube de um vídeo longo também tem **Capítulos**: partes com nome na barra de progresso do YouTube, a partir de marcações de tempo que o Bardo põe na descrição. **Escrever capítulos** faz o modelo de texto dividir a narração em capítulos com o modelo de prompt Capítulos, cada um começando numa frase, com um título curto.

Cada capítulo mostra seu tempo no corte como está agora (`m:ss`, ou `h:mm:ss` a partir de uma hora). Renomeie, remova, ou comece um capítulo uma frase antes ou depois; o primeiro sempre começa em 0:00. Um nome que você deixa sem salvar [fica com o capítulo](projects.md#unsaved). Os capítulos acompanham a narração, então aparar o corte no editor move os tempos junto.

**Incluir capítulos na descrição**, ligado a menos que você desligue, os coloca entre a descrição e o rodapé da conta, e eles contam nos 5.000 caracteres do YouTube; quando fariam a descrição passar disso, ou um título tem < ou >, eles ficam de fora com um aviso. Créditos no texto ocupam o espaço primeiro: capítulos que não cabem mais depois deles ficam fora do post. O YouTube só mostra capítulos quando há pelo menos três, cada um com pelo menos 10 segundos, o primeiro em 0:00. Capítulos que quebram uma regra, ou começam num trecho que o corte removeu, ficam fora da descrição com um aviso dizendo por quê, então nunca impedem um envio ou exportação. Uma narração feita depois dos capítulos pede que você os escreva de novo.

Um [corte](highlights.md) não tem roteiro narrado, então o Bardo não escreve capítulos para ele. Para ter capítulos, [escreva os metadados](#metadata) e depois digite os tempos na descrição do YouTube, um por linha, como `0:00 Abertura`, seguindo as mesmas regras. O Bardo não os confere, então releia-os depois de mudar a edição, e escrever os textos do YouTube de novo os substitui.

<a id="texts-check"></a>
## Uma segunda opinião sobre os textos

**Pedir revisão da IA**, sob os campos de cada rede ([mostrar](bardo:show/videos/publish#publish-texts-check)), faz o modelo da sua [revisão por IA](ai-providers.md#checks) ler os textos de todas as redes, a miniatura e os capítulos ao lado do que é dito no vídeo. Ele deixa notas sobre o que não funciona: uma promessa que o vídeo não cumpre, uma primeira linha desperdiçada, tags de outro assunto, um capítulo com o nome errado. O botão diz o preço. As notas não mudam nada, e nenhuma exportação ou envio espera por elas. Veja [A revisão dos textos do post](ai-reviews.md#post-texts).

<a id="disclosure"></a>
## Conteúdo sintético

Quando a voz do narrador está marcada como clone ou voz sintética realista, ou o corte usa um clipe interpretado de uma aparência realista ([Usar um clipe interpretado](capture.md#use)), ou a voz de um corte foi [trocada pela de um narrador](highlights.md#sound) ou [dublada](highlights.md#languages), ou um narrador desses fala [antes ou depois de um corte](highlights.md#narrated), cada rede pede que você diga isso, e o Bardo lembra você no post de cada rede, junto do [próximo passo](#next):

- **YouTube**: "Conteúdo alterado ou sintético", que a revisão do envio marca para você.
- **Instagram**: o rótulo "Informações de IA", que a revisão marca para você.
- **TikTok**: o rótulo de conteúdo gerado por IA, que você ativa no app do TikTok; o lembrete da revisão aparece quando o rascunho chega.
- **X**: o rótulo de feito com IA, que a revisão do envio marca para você. Ao postar uma exportação à mão, diga isso no texto do post.
- **Kick** não tem rótulo: diga isso no título.

O arquivo de metadados de uma exportação diz onde ativar o rótulo em cada rede.

Num vídeo cujo [dossiê](dossier.md#marks) usa *Fatos reais*, o aviso também vem ligado, com o motivo listado ao lado, quando o corte mostra uma [reconstituição](scenes.md#found) (uma cena desenhada de um acontecimento ou pessoa real), cenas desenhadas num visual que parece fotografia (um estilo do catálogo fotográfico, um visual aprendido ou um visual das notas do canal), um clipe que um modelo de vídeo fez a partir de mídia encontrada, um [modelo 3D](scenes.md#3d-model) ou uma [cena 3D escrita](scenes.md#3d-written). Você pode desligá-lo; a revisão continua dizendo por que ele estava ligado. As revisões do envio e da exportação também mostram o [material de terceiros](editor.md#reuse) no corte.

<a id="variety"></a>
## Aviso de variedade

As políticas de monetização de canais do YouTube recusam canais cujos vídeos parecem intercambiáveis. As revisões do envio e da exportação comparam o vídeo com os últimos que o canal fez (renderizados ou publicados, os cinco mais novos, a menos que você mude) e mostram um aviso quando ele repete a maior parte do que eles fazem. A [Visão geral](overview.md#variety) mostra o mesmo para um vídeo em andamento.

O Bardo compara o que já guarda, neste computador, sem custo e sem IA:

| O quê | Igual quando |
| --- | --- |
| Modelo do roteiro | o roteiro foi escrito com a mesma versão do mesmo [modelo](templates.md) |
| Tamanho do roteiro, número de cenas | a diferença é de 10% ou menos, ou de uma cena |
| Estilo visual | a maioria das cenas foi desenhada no mesmo visual |
| Primeiras palavras do roteiro, do título | as três primeiras palavras coincidem; maiúsculas, pontuação e qual é o número não contam |
| Visual da miniatura | a [miniatura](#thumbnail) salva usa o mesmo visual, com o texto no mesmo lugar |
| Mistura de tipos de cena | cenas compostas, desenhadas, encontradas e animadas vêm nas mesmas partes, com folga de 10% |
| Prompt da música | pelo menos metade das palavras mais longas é a mesma |

Algo conta como repetido quando mais da metade desses últimos vídeos é igual a este naquilo. O que o vídeo ainda não tem fica de fora, e com menos de quatro coisas para comparar não há aviso. O aviso nomeia cada coisa que se repete, com quantos dos últimos vídeos a têm, e cada nome abre o lugar onde mudar; uma mudança no modelo vale para os próximos roteiros.

O limite (75% do que foi comparado) e quantos vídeos entram na comparação são a regra prática do Bardo, não um número das redes; mude os dois em [Configurações › Checagens](checks-settings.md#variety). Um canal que mantém um formato de propósito fica abaixo do limite enquanto o que ele diz for novo. O aviso nunca bloqueia, e nada é enviado a lugar nenhum. Anúncios, [cortes](highlights.md) e vídeos soltos não são comparados, e um canal com menos vídeos do que a comparação pede não mostra nada.

<a id="credits"></a>
## Créditos

O que um render mostra e não é seu (filmagem encontrada, um clipe adaptado dela, uma importação declarada que não seja Própria, o terreno de um [mapa em relevo](scenes.md#3d-map)) recebe crédito em todo post. **Créditos**, na rede escolhida, mostra o bloco e para onde ele vai:

- **No fim do texto do post**, depois do rodapé, quando cabe no limite da rede.
- **Num cartão de créditos** no fim do vídeo, quando o texto não tem espaço: páginas pretas de texto branco, de pelo menos 3 segundos cada, contadas no limite de duração da rede, e o texto diz onde estão os créditos. Kick e TikTok sempre recebem o cartão; YouTube, Instagram e X recebem quando o bloco ocuparia mais da metade do limite de texto, ou não cabia no texto escrito quando o vídeo foi renderizado.

Um crédito traz o título e o autor, a licença e o endereço dela, que ele foi alterado (o Bardo recorta e redimensiona todo arquivo), de onde foi adaptado um clipe feito de mídia encontrada, e a página de origem. Depois vêm as condições (como um aviso, para NASA, Pexels e Pixabay, de que as pessoas, marcas ou agências mostradas não endossam o vídeo), os avisos das importações declaradas, o aviso de dramatização quando o vídeo mistura fatos e ficção, e a nota de CompartilhaIgual quando um crédito pede. O bloco fica no idioma do vídeo, e o `metadata.txt` da exportação também o leva.

Um arquivo de um [acervo próprio](media-banks.md#custom) também aparece em **Licenças afirmadas pela descrição de um acervo próprio**, com o valor que o acervo deu e a licença em que a descrição o leu, com o nome e a versão da descrição, para que uma ligação errada seja vista antes do post; a revisão do envio mostra o mesmo.

Se o texto cresceu depois do render e nem o texto nem o cartão comportam os créditos, a rede aparece como **Créditos não cabem**, e a revisão do envio e a exportação a recusam: encurte o texto ou renderize de novo para o vídeo terminar num cartão.

Um vídeo que mostra [trechos citados](editor.md#excerpts) de obras que você comenta também tem aqui **Salvar o registro…**: um arquivo de texto, para você, com cada trecho que o arquivo da rede mostra. Quando o arquivo postado não é o último renderizado, ele pergunta qual.

<a id="page-recheck"></a>
## Checando as páginas de novo

**Verificar as páginas de novo** pergunta a cada acervo de mídia, de graça, se ele ainda oferece cada arquivo encontrado que os renders mostram sob a licença que o Bardo registrou. Cada arquivo aparece como sem mudança, não oferecido mais, agora sob outra licença (com **Abrir a página**), ou não verificado agora (sem chave, limite do acervo, sem conexão). Um arquivo de um [acervo próprio](media-banks.md#custom) não é verificado: uma descrição não tem como consultar um resultado. Nunca impede a publicação: o registro de licença guarda o que a página dizia quando você aprovou o arquivo, e a decisão é sua.

<a id="review"></a>
## A revisão do envio

Uma conta conectada oferece **Revisar envio**, logo abaixo do nome da rede, assim que o post pode ir. Até lá, a linha ali diz o que vem antes: a conta a conectar, um render em andamento, que falta ou está desatualizado, textos que faltam ou passam dos limites da rede, ou um arquivo que não atende aos requisitos dela. A revisão abre no mesmo lugar e mostra exatamente o que vai:

- o arquivo, a conta e o título, a descrição e as tags (ou a legenda) do jeito que a rede os recebe;
- no YouTube, a [miniatura](#thumbnail) salva com **Enviar esta miniatura**, marcado;
- suas escolhas: visibilidade e conteúdo para crianças no YouTube, a capa e Mostrar também no Feed no Instagram, o rótulo de conteúdo sintético;
- no X, quanto o X cobra pelo post, e uma pergunta antes quando ele chegaria ao orçamento do X;
- onde vão os [créditos](#credits): no fim do texto ou no cartão em que o vídeo termina;
- quando vai (veja [abaixo](#schedule));
- se o projeto já tem um post nessa rede, uma caixa para substituí-lo no Bardo (o post continua na rede);
- quantas coisas feitas ao [adiantar](run-ahead.md#unseen) você ainda não olhou, com um caminho para a lista. Isso não segura nada.

Confirmar inicia o envio como tarefa, com o progresso aqui e em Tarefas. O YouTube aplica a miniatura assim que tem o vídeo; se recusar, o vídeo continua no ar e o post diz por quê. O mais comum é o canal não estar verificado para miniaturas personalizadas: verifique em youtube.com/verify. Em qualquer caso você pode aplicar a imagem no YouTube Studio a partir do arquivo exportado. Se o render, o corte, os metadados ou a miniatura mudarem com a revisão aberta, o Bardo fecha a revisão e pede que você revise de novo. Um vídeo que você manda [adiantar](run-ahead.md#post) pode ser postado sem esta revisão, só nas contas que você marcar. O guia de cada rede tem os detalhes: [YouTube](connect-youtube.md#upload), [Instagram](connect-instagram.md#upload), [TikTok](connect-tiktok.md#draft), [X](connect-x.md#upload).

<a id="commercial"></a>
## Divulgação comercial

Um post que promove algo diz isso, à parte do selo de [conteúdo sintético](#disclosure). A revisão do envio de um anúncio tem **Divulgação comercial**: **Nenhuma**, **Sua marca** (a sua própria marca ou negócio) ou **Parceria paga** (o produto de outra pessoa, promovido para ela). Ela começa por de quem é o produto na [página do produto](products.md): um produto seu começa em Sua marca, o de um cliente em Parceria paga. Quem decide é você; a mudança vale para aquele envio e fica guardada com o post. Cada rede recebe isso do seu jeito:

| Rede | Sua marca | Parceria paga |
| --- | --- | --- |
| YouTube | nada a marcar | o Bardo declara a promoção paga com o envio, que o YouTube mostra como **Inclui promoção paga**; quando o vídeo estiver no ar, **Abrir no YouTube Studio** deixa você conferir |
| Instagram | nada a marcar | o Bardo envia o selo **Parceria paga** com o Reel, com até duas contas de marca (o id da conta no Instagram); se o Instagram recusar o selo, o Bardo mostra o motivo e nunca publica sem ele |
| TikTok | ative **Divulgar conteúdo da publicação** e escolha **Sua marca** no app, antes de publicar o rascunho | o mesmo, escolhendo **Conteúdo de marca**; o TikTok não permite conteúdo de marca num post privado |
| X | nada a marcar | o Bardo envia o selo de parceria paga do X com o post |
| Kick | sem selo: um lembrete no `metadata.txt` | sem selo: um lembrete no `metadata.txt` para dizer isso no post |

Uma exportação é publicada à mão, então não leva selo: o `metadata.txt` de cada rede diz a divulgação e o que ativar ao publicar ([Exportar](exporting.md#folder)).

<a id="ad-review"></a>
## Antes de um anúncio ir ao ar

A etapa Publicação de um anúncio tem um cartão **Antes de este anúncio sair**, abaixo das redes:

- **Afirmações nos textos do post.** Escrever os metadados de um anúncio usa o [modelo](templates.md) Metadados de anúncio, e depois o modelo da sua [revisão por IA](ai-providers.md#checks) lê o título e o texto de cada rede e liga cada afirmação sobre o produto a uma afirmação da etapa [Briefing](brief.md), como a [checagem de afirmações](script.md#claims) faz com o roteiro. O cartão lista o que nenhuma afirmação sustenta. Depois que você edita os textos, ou o briefing muda, ele avisa: **Conferir os textos do post** confere de novo, mostrando o custo antes.
- **Os itens a confirmar**: cada afirmação sensível que o roteiro ou os textos usam, cada afirmação que nenhuma afirmação do briefing sustenta, um roteiro ou textos não conferidos como estão agora, uma afirmação que o produto não confirma mais, um produto numa categoria em que as redes têm regras próprias de anúncio, e um produto que é só uma ideia. Marque cada um, ou **Confirmar todos**.

**Exportar** e o botão de confirmar da revisão do envio ficam desligados até cada item ser confirmado; a revisão do envio lista os mesmos itens, marcados juntos. Um item que mudou (uma afirmação editada, uma frase nova) pede uma nova marcação. O que você confirmou fica guardado com o envio ou a exportação. O Bardo lembra e sugere padrões; cada decisão é sua.

<a id="states"></a>
## Estados do envio

| Estado | Significa |
| --- | --- |
| Aguardando envio | Revisado; a tarefa ainda não começou |
| Enviando | Mandando o arquivo; **Parar** mantém o que a rede já tem, **Retomar** manda o resto |
| Tentando de novo | Uma tentativa falhou no caminho; o Bardo tenta de novo em instantes |
| Processando | A rede tem o arquivo e está trabalhando nele |
| Ainda processando | O Bardo parou de esperar pela rede; **Verificar de novo** mais tarde |
| Agendado | No YouTube, privado até o horário de publicação |
| Agendado no Bardo | Instagram e X: o Bardo posta no horário, com o Bardo aberto ou o [agente em segundo plano](background-agent.md) ligado |
| Perdeu o horário | O Bardo estava fechado no horário; veja [Posts perdidos](missed-posts.md) |
| Acima do limite de publicação | Na fila até a rede aceitar mais posts |
| Enviado | Na rede, com o link |
| Mantido privado | O YouTube manteve privado embora você tenha pedido mais: veja [as possíveis causas](platform-audits.md#youtube-private) |
| Rascunho no TikTok | Na caixa de entrada do TikTok, para você finalizar no app |
| Envio parado, Envio falhou | Parado por você ou recusado; **Retomar** ou **Tentar de novo** quando puder continuar |

<a id="schedule"></a>
## Agendamento

Cada rede agenda do seu jeito:

- O **YouTube** aceita um horário de publicação. Na revisão, escolha **Agendar** e digite a data e a hora, lidas no fuso horário do seu computador: o Bardo envia o vídeo como privado e o YouTube o torna público nesse horário sozinho, mesmo com o Bardo e o computador desligados. Até lá, **Mudar horário** e **Cancelar agendamento** mudam isso no YouTube. Mais em [Agendar no YouTube](connect-youtube.md#schedule).
- O **Instagram** não aceita horário de publicação de apps. Com **Agendar**, o Bardo envia o arquivo antes e publica o Reel ele mesmo nesse horário, então deixe o Bardo aberto e o computador ligado, ou ligue o [agente em segundo plano](background-agent.md), que envia com o Bardo fechado. Até lá, **Mudar horário** dá outro horário a ele. Se nenhum dos dois estiver rodando, nada é postado e o Bardo pergunta o que fazer quando abrir: veja [Posts perdidos](missed-posts.md).
- O **X** também não recebe horário de publicação de apps: agenda como o Instagram, com o Bardo fazendo o post no horário. Veja [Agendar um post](connect-x.md#schedule).
- O **TikTok** recebe um rascunho na sua caixa de entrada, nunca um post. Você cola a legenda, escolhe quem pode assistir e posta ou agenda no app do TikTok. O Bardo não agenda rascunhos.

Um horário que já passou é recusado quando você confirma.

<a id="export"></a>
## Exportar

**Exportar** grava uma pasta por rede escolhida com o arquivo renderizado e um arquivo de metadados para copiar, para postar à mão em qualquer uma das cinco redes. É o jeito de postar na Kick, e funciona para as outras também. **Exportar**, abaixo do nome de uma rede, exporta só ela; **Exportar (n)**, acima da lista, exporta todas as marcadas. Veja [Exportação](exporting.md).

<a id="post"></a>
## A publicação

A seção **Publicação**, logo abaixo do nome da rede, acompanha o post depois que ele está no ar:

- Um envio vincula o post sozinho.
- Para um post que você fez à mão, cole o link e escolha **Marcar como publicado**: depois da exportação, o campo do link é a primeira coisa abaixo do nome da rede. Sem link nele, ou com um que não é de um post nessa rede, o botão põe o teclado no campo e diz o motivo abaixo dele; Enter no campo faz o mesmo que o botão. **Trocar link** e **Desvincular** corrigem um link errado; desvincular remove os números dele no Bardo, e o post continua na rede. Pelo teclado, desvincular continua do campo para o próximo link.
- Um rascunho do TikTok mostra a legenda com **Copiar legenda**; depois de postar no app, marque como publicado com o link.

Posts vinculados têm os números em [Desempenho](performance-metrics.md): os números públicos do YouTube com uma chave da YouTube Data API, e os números próprios de cada conta conectada.
