---
id: run-ahead
title: Adiantar
group: production
---

# Adiantar

**Adiantar** deixa o Bardo dar sozinho os próximos passos de um vídeo, até uma etapa que você escolhe. Ele dá os mesmos passos, na mesma ordem e pelos mesmos preços de quando você aperta os botões, e para onde teria que perguntar algo a você. Você começa um vídeo por vez e aceita o que pode dar errado antes de começar. Hoje ele vai do [Dossiê](dossier.md), passando por [Roteiro](script.md), [Narração](narration.md), [Cenas](scenes.md), [Clipes](clips.md) e [Render](render.md), até [Publicação](uploading.md), onde escreve os textos dos posts e exporta. Ele só posta nas contas que você marcar para isso.

<a id="start"></a>
## Começar

**Adiantar…**, no cabeçalho de um vídeo aberto, abre o formulário. O botão aparece enquanto o próximo passo do vídeo é um que o Bardo pode dar. Numa janela com menos de 1200 px de largura, fica só o ícone; a dica dele tem o nome e, enquanto o botão está apagado, o motivo. **Aprovar e adiantar…**, ao lado de **Aprovar** em [Ideias](themes-ranking.md#review), começa o vídeo de uma ideia e abre o mesmo formulário nele. O formulário pergunta:

- **Última etapa**: o Bardo faz esta etapa e para antes da seguinte. Se ele vai passar por Cenas sem nada escolhido em [Quem aparece](scenes.md#who-appears), o formulário avisa que o planejador de cenas vai criar o elenco e os lugares. Para usar o seu Mundo, pare na **Narração**, escolha em Cenas e adiante de novo; se o vídeo já tem narração, escolha lá antes.
- **Antes do roteiro**: em um vídeo cujo dossiê ainda não tem entradas, se deve pesquisar o assunto antes, com que profundidade, e se deve escrever a bíblia da história. Um vídeo sem dossiê também pergunta o que ele usa: fatos reais, mitos e lendas, ficção. Cada um roda no máximo uma vez. Com a pesquisa marcada, você também pode marcar [**Usar mídias encontradas**](#found).
- **Parar quando o roteiro tiver afirmações sinalizadas**: ligado, a menos que você desligue. Quando a [checagem do dossiê](script.md#dossier-check), ou a [checagem de alegações](script.md#claims) de um anúncio, sinaliza algo no roteiro que o Bardo escreveu, ele para e você decide. Desligado, ele segue, e as sinalizações ficam na lista do que não foi visto. Só aparece enquanto o roteiro ainda vai ser escrito.
- **Rascunhos dos clipes**: quando o modelo do vídeo faz [rascunhos primeiro](clips.md#drafts), se ele para nos rascunhos ou segue e faz a versão final de cada rascunho que fez. Indo além dos clipes, a primeira opção mantém os rascunhos e renderiza o vídeo com eles.
- **Música e miniatura**: quando o vídeo não tem música e o Bardo vai passar por Render, **Compor a música**; quando um vídeo longo não tem miniatura salva e o Bardo vai até a Publicação, **Fazer a miniatura**. As duas vêm ligadas, a menos que você desligue. Quando uma não pode ser feita, por falta de chave, a escolha fica desligada e o formulário diz por quê. Veja [Música e miniatura](#extras).
- **Dinheiro**: o **Teto do vídeo**, que vale para o vídeo inteiro e não só para esta vez, e que você pode mudar aqui, o que o vídeo já gastou e quanto custam os passos até a última etapa. Pesquisa e bíblia da história entram pelo máximo que podem custar. Quando já dá para saber onde o Bardo pararia, o formulário diz; você pode começar mesmo assim.

Quando uma etapa tem texto que você digitou e [não salvou](projects.md#unsaved), uma linha no alto do formulário diz qual é: o Bardo segue o que está salvo. Você pode começar mesmo assim.

Abaixo fica o que pode acontecer quando ninguém está olhando, e **Aceito estes riscos**. **Começar** só funciona com essa caixa marcada. O Bardo lembra as suas escolhas para o próximo vídeo do canal, nunca uma caixa de aceite. Com **Publicação** como última etapa, o formulário também pergunta [onde postar](#post).

Um vídeo arquivado não pode ser adiantado, nem um narrado por uma [performance gravada](capture.md), nem um cuja pasta do projeto sumiu: o botão fica desligado, a dica dele diz qual é o caso, e uma linha sob as etapas também, com **Desarquivar** ou **Localizar…** quando isso resolve. Um vídeo postado, ou em que não resta nada para o Bardo fazer, não oferece o botão. Um [corte](highlight.md) pode ser adiantado até o render ou até a Publicação.

<a id="strip"></a>
## Enquanto adianta

Uma linha sob as etapas do vídeo diz até onde ele vai, o passo em andamento, quanto o vídeo gastou do teto e quanto disso foi agora. A [Visão geral](overview.md#next-steps) mostra **Adiantando** no lugar do próximo passo do vídeo, e [Tarefas](jobs.md) marca com **Adiantado** as tarefas que ele começou.

Você pode continuar trabalhando. Enquanto uma tarefa sua roda no vídeo, ele espera; depois segue do vídeo como você deixou. O que você escreve, confirma ou aceita continua seu. Ele nunca substitui um roteiro, uma entrada, uma imagem ou um clipe em uso: quando um passo faria isso, ele para. Os clipes que as tarefas dele fizeram entram nas cenas sozinhos; um que já esperava por você continua seu para manter ou descartar, e uma cena que mostra um rosto antigo também fica com você.

Ele não acrescenta nada ao seu [Mundo](world.md). Uma cena que mostra alguém ou algo que ainda não tem imagem no Mundo faria essa imagem ser desenhada para lá, então ele para e deixa o desenho com você.

**Parar** não começa nada novo, e um passo que ainda esperava a vez em Tarefas é cancelado. Um passo já enviado a um provedor termina sozinho, porque já foi pago, e o que ele salva fica como não visto. Para cancelar esse também, use [Tarefas](jobs.md#cancel).

Ele só segue com o Bardo aberto. Feche o Bardo e ele retoma quando você abrir de novo, sem dar nem pagar uma segunda vez um passo já terminado.

<a id="found"></a>
## Com mídias encontradas

**Usar mídias encontradas**, desligado até você marcar, deixa o Bardo trazer imagens e filmagens dos [acervos de mídia](media-banks.md) para o [dossiê](dossier.md#media) depois da pesquisa, para o plano de cenas poder usá-las. Precisa de um acervo ligado. Antes do roteiro, ele dá três passos, cada um no máximo uma vez:

1. Busca em todos os acervos ligados com os [termos de mídia](dossier.md#media-terms) do dossiê, de graça.
2. Faz a [revisão de mídia](dossier.md#media-review) ler o que essa busca encontrou, paga como quando você aperta o botão; o formulário a conta pelo máximo que pode custar.
3. Aprova e baixa o que passa, da melhor adequação para a pior e no máximo 30.

Um candidato só passa quando a revisão o leu e não avisou de nada, o acervo não informa nenhuma restrição, a licença é uma que o Bardo oferece e a adequação é 70 ou mais. Os outros esperam por você na aba Mídia, assim como tudo o que já estava lá: o Bardo só aprova o que a busca dele encontrou.

Não encontrar nada, ou nada que passe, não o para: o roteiro vem em seguida, e a linha sob as etapas diz que nenhuma mídia encontrada foi usada, e por quê. Os [créditos](uploading.md#credits) vão em todo post, como sempre. A revisão lê uma versão pequena de cada imagem e, de uma filmagem, um quadro só, então olhe o que ele aprovou: está na lista do que você [não viu](#unseen).

<a id="extras"></a>
## Música e miniatura

Com **Compor a música** ligado, o Bardo escreve o [prompt da música](script.md#music) a partir da narração logo antes do render, pede à ElevenLabs uma faixa com a duração da narração e a coloca sob a voz, como **Usar esta faixa** faz. Um prompt que você já escreveu é usado como está. Anúncios e cortes não têm essa opção.

Com **Fazer a miniatura** ligado, depois dos textos dos posts o Bardo escreve o texto e o prompt do fundo da [miniatura](uploading.md#thumbnail) a partir do roteiro, pede o desenho do fundo, monta a imagem e a envia com a exportação do YouTube. O que você já começou fica: um fundo que você escolheu vira a miniatura com o seu texto, de graça.

- Os dois preços entram no que o formulário diz que os passos custam, e contam para o teto do vídeo.
- O Bardo nunca substitui uma música em uso, uma faixa que espera o seu sim ou uma miniatura que você salvou. Uma faixa de música vazia que você silenciou quer dizer que você não quer música.
- Cada um é pago uma vez. Se um falha, o Bardo para, e **Continuar** segue sem ele: a linha sob as etapas avisa.
- A chave da ElevenLabs precisa da permissão **Music**, em um plano pago. O Bardo só descobre isso tentando: quando a última tentativa foi recusada, a escolha começa desligada, e você pode ligar depois de dar a permissão.

Ouça a música e olhe a miniatura depois: as duas estão na lista do que você [não viu](#unseen).

<a id="render"></a>
## No render

No Render, ele primeiro confere o corte e os codificadores deste computador, por alguns segundos, e depois renderiza um arquivo para cada conta do canal que não tem um ou tem um desatualizado; um vídeo sem nenhuma conta ganha um arquivo para cada rede. Uma rede que uma verificação [bloqueia](render.md#gates) fica sem arquivo, e o Bardo diz qual; a lista do que você não viu e a etapa Render dizem por quê. Renderizar é grátis e só substitui o último arquivo de cada rede. Se você nunca abriu o corte no [editor](editor.md), a lista do que você não viu avisa.

<a id="publish"></a>
## Nos posts e na exportação

Na Publicação, ele escreve o [texto do post](uploading.md#metadata) de cada rede quando o vídeo não tem nenhum, e [exporta](exporting.md) uma pasta para cada rede, com o arquivo, o texto, os capítulos que você salvou e a miniatura, sua ou a que ele [fez](#extras). Textos que o vídeo já tem são usados como estão: escrever de novo trocaria todos, então o Bardo deixa isso com você. Um texto que quebra uma regra da rede, ou em que os créditos não cabem, deixa só essa rede de fora: as outras são exportadas, e então ele para.

Ele nunca confirma por você um item da [revisão de um anúncio](uploading.md#ad-review): em um anúncio com algo a confirmar, ele escreve os textos, checa e para antes da exportação.

<a id="post"></a>
## Postagem

Com **Publicação** como última etapa, o formulário lista as contas do canal no YouTube, no Instagram e no TikTok em **Postagem**. Nenhuma vem marcada, e sem nenhuma marcada nada é postado: ele termina com os arquivos exportados. Marque as contas em que o Bardo pode postar este vídeo e escolha como, do jeito que a [revisão do envio](uploading.md#review) perguntaria:

| Rede | O que você escolhe |
| --- | --- |
| YouTube | assim que processar ou em um horário, a visibilidade, se é conteúdo para crianças e se envia a [miniatura](uploading.md#thumbnail) salva |
| Instagram | assim que processar ou em um horário, Mostrar também no Feed e o quadro da capa |
| TikTok | nada: um rascunho chega na caixa de entrada do app, e você termina e posta por lá |

**O que vai ser postado** diz então, conta por conta, o que sai, que talvez ninguém tenha assistido ao vídeo nem lido os textos dele, e que o que já chegou a uma rede só pode ser removido lá. Isso pede um aceite próprio, **Aceito que o Bardo poste este vídeo sem a minha revisão**, que se desmarca quando você muda algo ali. O Bardo lembra os ajustes para o próximo vídeo do canal, nunca quais contas você marcou. Um vídeo que já foi exportado pode ser adiantado só para ser postado.

O X não está na lista: ele pede que os apps mostrem cada post a você antes de publicar, e um adiantamento não faz essa pausa. Poste lá pela [etapa Publicação](connect-x.md#upload). O Kick não recebe envios de apps.

Depois da exportação, o Bardo confere os arquivos e começa todos os envios de uma vez. Uma conta que algo bloqueia fica de fora, com o nome dela na linha, e as outras vão: ela não está mais conectada, há outro canal conectado no lugar, o vídeo já tem um post lá, ou o horário que você escolheu passou antes de o vídeo ficar pronto. O rótulo de [conteúdo sintético](uploading.md#disclosure) é definido como na revisão do envio, e nunca é tirado. Um post agendado segue as [regras](uploading.md#schedule) de sempre, então um Reel precisa do Bardo aberto ou do [agente em segundo plano](background-agent.md) na hora dele.

Cada conta recebe o vídeo uma vez. Se um envio falha, o Bardo para e não envia o vídeo de novo, nem quando você continua: veja a etapa Publicação, onde você pode tentar de novo. A linha sob as etapas diz qual é a rede, e quais posts já saíram.

Se todas as contas ficaram de fora porque o horário passou, ou porque o vídeo já tem um post lá, continuar não mudaria nada e o botão não aparece: poste pela etapa Publicação, ou feche a linha e adiante de novo com outro horário.

<a id="halts"></a>
## Quando ele para

Ele para com o motivo e o que fazer, no vídeo e na Visão geral:

| Motivo | O que fazer |
| --- | --- |
| Passaria do teto de gasto do vídeo | Aumente o teto ou dê o passo você |
| O [orçamento](costs.md) de um provedor acabou | Aumente o orçamento ou espere o mês que vem |
| Um modelo não tem preço | Defina o preço em Custos |
| Não há chave de um provedor | Salve em [Configurações › Chaves e planos](api-keys.md) |
| O modelo escolhido para a [revisão por IA](ai-providers.md#checks) não tem chave, ou não é mais oferecido | Salve a chave dele, escolha outro modelo ou deixe **Revisão por IA** em **O mesmo que escreve** |
| O roteiro tem afirmações sinalizadas | Veja na etapa Roteiro; continuar segue com elas como estão |
| Um passo falhou, ou a resposta se perdeu | Leia o motivo em Tarefas e tente de novo por lá, ou continue; se foi a música ou a miniatura, continuar segue sem ela |
| Você parou, ou cancelou a tarefa dele | Continue quando quiser |
| O último passo não mudou nada | Veja o que ele deixou; continuar dá o passo mais uma vez |
| O Mundo ainda não tem imagem de algo que as cenas mostram | Desenhe as imagens você desta vez, ou desenhe essa imagem em [Mundo](world.md), e continue |
| Um rascunho não pode mais virar versão final | Faça um clipe novo para os que você quer melhores; continuar deixa como rascunho |
| O corte mostra clipes cujo arquivo sumiu | Eles sairiam pretos: traga os arquivos de volta ou faça esses clipes de novo |
| Nenhuma rede pode ter o arquivo renderizado | Mude o corte, ou os [ajustes](render.md#settings) da rede, na etapa Render |
| O produto, o cartão final ou uma cena composta espera por algo | Confira ou componha em [Cenas](scenes.md) |
| Uma cena livre está a escrever, parada, ou as palavras dela mudaram | Escreva, continue, filme com as novas palavras ou volte atrás em [Cenas](scenes.md#custom) |
| Uma cena 3D está a preparar ou a escrever, as palavras dela mudaram, o programa dela veio em um pacote, ou só o processador pode desenhá-la | Prepare, escreva, use as novas palavras ou desenhe você mesmo em [Cenas](scenes.md#3d) |
| A revisão de um anúncio espera por você | Revise e exporte na etapa Publicação |
| Uma rede não tem texto de post e outras têm | Gere de novo por lá, o que troca todos, ou siga sem ela |
| Um texto de post quebra uma regra da rede, ou os créditos não cabem nele | Corrija ou encurte por lá; o que podia ser exportado já foi |
| Nenhuma conta marcada pôde receber o post | Resolva o que a linha diz de cada uma e continue; ou poste você na etapa Publicação |
| Um arquivo encontrado não pôde ser baixado | Tente de novo em Tarefas, ou continue sem ele |
| O próximo passo é seu | Dê o passo: confirmar entradas suas, escolher entre dois roteiros, uma imagem nova ou um clipe que espera por você, escolher um narrador, uma narração em que as cenas não foram planejadas |
| O vídeo foi arquivado, movido ou postado | Nada: esta vez termina aqui |

**Continuar** segue dali, com as mesmas escolhas. Depois de um passo que falhou, ele dá o passo de novo, e paga de novo, a menos que você tenha tentado de novo em Tarefas antes; uma pesquisa, bíblia da história, busca de mídia, revisão de mídia, música ou miniatura que falhou não é refeita pelo Bardo, e ele segue sem ela. Quando algumas imagens ou clipes de um passo falharam, os outros ficam, e continuar faz só o que ainda falta. Um render que parou segue com os arquivos que faltam, de graça, ou recomeça se você mudou o corte, e uma exportação que parou segue com as redes que faltam. Uma resposta perdida pode ter sido cobrada, por isso o Bardo nunca a envia outra vez sozinho.

O preço de um provedor só é conhecido depois da chamada, então o vídeo pode terminar um pouco acima do teto.

<a id="unseen"></a>
## O que você não viu

Tudo o que o Bardo escreveu ou confirmou por você fica **Não visto** até você olhar: cada entrada que ele confirmou no dossiê, cada [mídia encontrada](#found) que ele aprovou, o roteiro, a narração, o plano de cenas, cada retrato, a imagem de cada cena, cada clipe, a música que ele compôs, cada arquivo renderizado, o texto do post de cada rede, a miniatura que ele fez e cada post. As etapas mostram quantos são, a própria coisa diz isso (um olho no número da cena, e **Não visto** quando você a escolhe), e **Não vistos** na linha sob as etapas abre a lista, por etapa, com uma miniatura quando há imagem, quando cada um foi feito e, no roteiro, na narração, na música e no plano, quanto custou. Quando não há linha ali, a lista está no menu ⋯ do cabeçalho. As entradas com número vêm primeiro, porque um número errado é o erro mais fácil de deixar passar. No topo ficam as afirmações que a checagem sinalizou, contadas, uma [duração bem fora](script.md#runs) do que o vídeo busca e o aviso de que [nenhuma checagem leu](narration.md#generate) o que o roteiro afirma. Esses dois últimos avisos nunca interrompem o que está adiantando. As notas abertas da [revisão do roteiro](ai-reviews.md#by-itself), da [revisão do plano de cenas](ai-reviews.md#scene-plan), da [revisão das imagens](ai-reviews.md#pictures) e da [revisão dos clipes](ai-reviews.md#clips), que também nunca param nada, ficam sob o roteiro, as cenas e os clipes, as da [revisão das entradas do dossiê](ai-reviews.md#dossier) sob o dossiê, as da [revisão da narração](ai-reviews.md#narration) sob a narração, e as da [revisão dos textos do post](ai-reviews.md#post-texts) sob a Publicação. O Bardo passa por um vídeo sem música, se você desligou essa escolha ou ela falhou, e por um longo cujo post do YouTube não tem miniatura ou capítulos: os dois aparecem aqui, acima dos arquivos e dos textos do post. Os arquivos renderizados vêm com os avisos das verificações deles e, quando o corte mostra mídia encontrada, com o que as licenças dela pedem, que cabe a você conferir, e o aviso de quanto do corte ela ocupa, e os posts com a situação de cada um e um botão que abre o post na rede.

**Abrir** leva à etapa, no primeiro item da lista dela; um clique em uma entrada, em uma mídia encontrada, em uma cena, na música, em um arquivo, em um texto de post ou na miniatura da lista abre o que você clicou. **Marcar como visto** tira um da lista, **Marcar estes como vistos** tira os de uma etapa, e **Marcar tudo como visto** pergunta antes. Editar uma entrada, a aparência de uma mídia encontrada, o roteiro, o plano de cenas, um texto de post ou a miniatura também marca como visto, assim como pôr outra coisa no lugar. Um post só sai da lista quando você marca. Marcar não muda mais nada, e nada fica travado enquanto algo não foi visto: a etapa Publicação e a revisão do envio só dizem quantos são, com um caminho para a lista.

As marcas ficam com o vídeo: uma cópia em outro idioma, um [backup](backup.md) e um vídeo compartilhado as mantêm. Um backup traz de volta parado o que estava adiantando, nunca em andamento.
