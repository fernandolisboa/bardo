---
id: script
title: Roteiro
group: production
place: videos/script
tour: script
---

# Roteiro

O roteiro é o que o narrador vai dizer. O modelo de texto escreve, ou você mesmo; depois você edita, e todas as etapas seguintes partem dele. Ele fica na etapa [Roteiro](bardo:go/videos/script) de um projeto, numa página só dele. Três abas dividem a etapa: **Roteiro**, **Música** (o prompt dela e as faixas feitas a partir dele) e **Outros idiomas**. Uma aba com algo esperando por você diz isso no nome, como **Música · para revisar**, ou com um ponto depois dele onde a janela é estreita demais para as palavras. [Mostre a etapa para mim](bardo:tour/script).

Um ⓘ continua ao lado do que custa dinheiro (**Gerar roteiro** e escrever de novo, as checagens, o prompt da música e as faixas, **Fazer versão**) e ao lado da nova versão que aguarda, porque aceitá-la substitui o seu roteiro. O que é uma versão e o que **Versões em outros idiomas** faz são frases do menu de ajuda, atrás do **?** do cabeçalho, enquanto estão na tela; o que **Usar esta faixa** faz aparece embaixo de uma faixa que aguarda a sua resposta.

<a id="write"></a>
## Gere e depois edite

**Gerar roteiro** pede ao modelo de texto um roteiro montado a partir do **modelo de roteiro** ([Modelos de prompt](templates.md)), do canal (nome, nicho, temas, visual e idioma), da ideia aprovada, do tom e do estilo de roteiro do narrador e do [formato](projects.md#format) do vídeo: de 45 a 60 segundos de narração para um Short, de 8 a 10 minutos para um vídeo longo, a menos que o projeto escolha a própria [duração](projects.md#length). Quando a ideia tem uma [primeira frase](themes-ranking.md#suggest), o roteiro abre com ela: o modelo de texto pode enxugar a frase, não trocá-la por outra abertura. O modelo pede um único fio condutor do começo ao fim, uma história na ordem em que aconteceu ou uma explicação construída passo a passo, escrita de um jeito que dê para mostrar, porque as [cenas](scenes.md#plan) são planejadas a partir dela. A geração roda como tarefa, então você pode continuar trabalhando; é preciso uma chave do modelo de texto ([Suas chaves de API](api-keys.md#providers)).

Um [anúncio](brief.md) é escrito a partir do **modelo de roteiro de anúncio**, com o que o briefing dele guarda: o produto, com quem o anúncio fala, o ângulo e o formato dele, as afirmações numeradas do briefing, a oferta, a chamada para ação e o que precisa e o que nunca pode ser dito. O modelo pede o gancho nos dois primeiros segundos, o produto citado no máximo até a metade, frases curtas, de cerca de quatro a nove palavras, e a chamada para ação por último, com as suas palavras, numa frase só dela. O roteiro de um anúncio mira 2 segundos a menos que a duração do projeto, para o vídeo terminar no tempo: cerca de 26 a 32 palavras em 15 segundos, cerca de 58 a 70 em 30. Ele só pode dizer o que as afirmações do briefing dizem, e a [checagem de afirmações](#claims) lê o roteiro assim que ele é escrito. Num produto do tipo *ideia*, o modelo de texto é avisado de que se trata de um conceito: o roteiro fala do que ele faria e nunca diz que dá para comprar ou usar hoje.

Depois que o roteiro chega aqui, ele é seu: digite direto nele e use **Salvar** ([Salvar as suas edições](#save)). Cabem até 60.000 caracteres. Embaixo do texto, uma linha que acompanha o que você digita diz quantas palavras ele tem, [cerca de quanto ele dura](#runs) e a duração que o vídeo busca.

Um roteiro escrito enquanto o Bardo [adiantava](run-ahead.md#unseen) o vídeo fica marcado como **Não visto** embaixo do texto, com **Marcar como visto**. Editar também marca como visto.

<a id="own"></a>
## Escrever o seu

Se você já tem um texto, ou não tem uma chave do modelo de texto, **Escrever o meu**, ao lado de **Gerar roteiro**, abre a página vazia para você digitar ou colar. Nada existe até você **Salvar**: o que você digitou até ali fica marcado como **Não salvo** e [continua com o vídeo](#unsaved), e **Voltar** leva de novo às duas opções enquanto a página está vazia. O primeiro **Salvar** cria o roteiro, sem custo, e a [narração](narration.md) abre.

A partir daí é um roteiro como qualquer outro: a mesma linha diz quanto ele dura, cada checagem é um botão com o preço e nenhuma começa sozinha, e [adiantar](run-ahead.md) segue a partir da narração. Você ainda pode pedir um roteiro: **Gerar de novo** coloca o do modelo de texto [ao lado do seu](#review), e o seu continua até você aceitar o novo.

Um [anúncio](brief.md) precisa do briefing confirmado antes, seja quem for que escreva o roteiro, e a [checagem de afirmações](#claims) espera você pedir. Uma [versão em outro idioma](#versions) é adaptada do original, então não oferece isto.

<a id="page"></a>
## Ler e corrigir na página

O roteiro aparece em tamanho de leitura, com cada frase da narração numa linha. Essas quebras servem só para ler: abrir um roteiro nunca o altera, e toda quebra que você digita ou cola fica guardada como parte dele. Uma quebra que você apaga entre duas frases volta quando você salva.

O que as checagens têm a dizer fica ao lado do texto, ou embaixo dele numa janela estreita, e cada frase que uma nota aponta fica marcada na página:

- Clique numa frase marcada, e a nota dela aparece ao lado do texto. Numa janela estreita, a nota aparece resumida logo embaixo do texto.
- Clique numa nota, ou no botão **Mostrar no texto** dela, e o texto vai até a frase.
- Uma nota cuja frase você reescreveu ou apagou diz **Estas palavras não estão mais no texto**. As outras marcas continuam nas frases delas enquanto você digita.

Notas sobre o roteiro todo não marcam nada. As marcas nunca fazem parte do roteiro, e nada delas é enviado. O que você copia é o roteiro como foi escrito, sem as marcas nem as linhas que a página acrescentou. **Tab** sai do texto para o próximo controle; desfazer, copiar e colar funcionam como em qualquer campo, também pelo menu do botão direito.

<a id="shape"></a>
## Construído para o formato

Um Short e um vídeo longo são construídos de jeitos diferentes, e o modelo do Bardo pede cada um a seu modo:

- **Um Short** abre já dentro da história, sem saudação nem preâmbulo. As primeiras frases são curtas, para a [imagem mudar](scenes.md#plan) a cada uma. Tem uma ideia só, uma virada depois do meio, e para na frase que fecha, em vez de resumir.
- **Um vídeo longo** abre com uma promessa. Cada parte abre a próxima pergunta antes de fechar a sua, algo novo aparece a cada um ou dois minutos, mais ou menos, e o final entrega o que o título prometeu.

Um projeto com [duração](projects.md#length) própria é construído como um Short, seja qual for o formato. Onde o [estilo aprendido](styles.md#in-use) do vídeo diz outra coisa sobre como o roteiro é construído, vale o estilo.

O modelo também pede frases fáceis de dizer e de acompanhar de ouvido, e nada do texto que soa artificial, que a [revisão do roteiro](#script-check) procura depois. E mostra a quem escreve as primeiras palavras dos últimos vídeos do canal, os mesmos com que o [aviso de variedade](uploading.md#variety) compara, para o novo roteiro abrir de outro jeito.

<a id="runs"></a>
## Cerca de quanto ele dura

**48 palavras · cerca de 0:20 · alvo de 0:45 a 1:00**: a duração é calculada pelo texto, a umas 150 palavras por minuto, o ritmo que o modelo pede. A **Velocidade** do narrador ([Narradores](personas.md#presets)) entra na conta quando uma voz da ElevenLabs lê com o Multilingual v2; o Eleven v4 e as vozes do Google não aceitam uma velocidade exata. O alvo é a duração do [formato](projects.md#format) do vídeo, ou a [duração](projects.md#length) própria quando ele tem uma; um anúncio busca 2 segundos a menos.

Um roteiro que fica um quarto ou mais abaixo do mínimo, ou acima do máximo, que o vídeo busca ganha um aviso sob o texto e acima do preço da [narração](narration.md#generate), dizendo por quanto. A narração, as cenas e as imagens delas são pagas sobre essa duração, então este é o momento mais barato para mudar. Isso não trava nada: um roteiro que você quer curto pode continuar curto.

<a id="review"></a>
## Uma nova versão para revisar

**Gerar de novo** pede um roteiro inteiramente novo sem mexer no seu. Quando só uma parte está errada, diga antes em **O que deve mudar**, em até 500 caracteres ("abra com a tempestade e corte a parte do seguro"): quem escreve recebe o seu roteiro como está salvo e a sua nota, faz o que ela pede e mantém o resto. Em branco, o roteiro é escrito do zero, como o primeiro.

A nota é uma direção, não uma regra: um [anúncio](brief.md) continua dizendo só o que as afirmações do briefing dizem, e um vídeo continua contando as entradas do [dossiê](dossier.md) conforme a marca delas. Enquanto o editor tem edições não salvas, a nota espera você salvar; uma pergunta aberta sobre o custo dela fecha quando você começa a editar. Se a escrita parar, a nota continua no campo para enviar de novo.

O novo roteiro espera acima do seu como **Novo roteiro para revisar**, com o que você pediu para mudar:

- **Aceitar o novo roteiro** substitui o atual, com as edições que você salvou nele. As edições [não salvas](#unsaved) continuam na página.
- **Manter o atual** descarta o novo.

Até você decidir, a etapa Roteiro mostra **Nova versão para revisar**.

<a id="save"></a>
## Salvar as suas edições

**Salvar** guarda o que você digitou, e um roteiro que o modelo de texto escreveu fica marcado como **Editado**. **Descartar alterações** volta ao roteiro salvo por último; **Ctrl+Z** traz as edições de volta, até você abrir outro vídeo ou fechar o Bardo. O que foi feito a partir de um roteiro anterior, como a narração, passa a aparecer como **Desatualizada** ([Narração](narration.md#stale)).

<a id="unsaved"></a>
## O que você ainda não salvou

O texto que você digitou e não salvou fica com o vídeo dele. Abra outro vídeo ou outro projeto, vá para outra tela ou feche o Bardo: quando você voltar, ele está na página como você deixou, marcado como **Não salvo**, com **Salvar** e **Descartar alterações** acima dele. O mesmo vale para o que você escreveu em **O que deve mudar** e para as suas edições no [prompt de música](#music): ali, **Gerar de novo** e **Gerar música** esperam você salvar ou descartar as edições, já que o primeiro as substituiria e o segundo parte do prompt salvo.

Enquanto você não salva, todo o resto segue o roteiro salvo: a narração, as checagens e os preços. Um projeto que você [exporta](your-projects.md) leva só o roteiro salvo. As outras etapas guardam do mesmo jeito o que você digitou ([Texto que você não salvou](projects.md#unsaved)).

Quando o próprio roteiro é trocado e você tem edições não salvas, por exemplo porque aceitou uma nova versão, a página mantém as suas edições e um aviso diz isso. **Ver o novo roteiro** mostra o que está salvo, para comparar. **Salvar** coloca o seu texto no lugar dele, e **Descartar alterações** mostra o novo roteiro.

<a id="cost"></a>
## Quanto custa

Antes de gerar, o botão diz quanto a chamada vai custar pelas tarifas do provedor; com algo em **O que deve mudar**, ela conta também o seu roteiro e a nota. Num anúncio, ela inclui a checagem de afirmações que vem depois do roteiro; num vídeo cujo [dossiê](dossier.md) tem uma entrada confirmada, a checagem do dossiê que vem depois dele. Se a chamada passaria de um dos seus orçamentos, o Bardo pergunta antes de começar. Quanto o projeto já gastou fica sob o nome dele ([Projetos e etapas](projects.md#cost)).

<a id="claims"></a>
## A checagem de afirmações

Só um anúncio tem; um vídeo é checado contra o dossiê ([A checagem do dossiê](#dossier-check)). A cada roteiro de anúncio que o modelo de texto escreve, a mesma tarefa faz uma segunda chamada, pequena, ao modelo da sua [revisão por IA](ai-providers.md#checks), que lê o roteiro e lista o que ele diz sobre o produto: o que é, o que faz, quanto custa, qualquer número, comparação, resultado ou promessa. Cada ponto fica ligado a uma afirmação do [briefing](brief.md#claims), ou a nenhuma. A **Checagem de afirmações**, ao lado do roteiro, mostra o resultado:

- **Tudo o que o roteiro diz tem base**, ou quantos pontos estão sem base. Cada um deles aparece com a frase que o diz e, embaixo, o que ela diz. Um roteiro que não diz nada sobre o produto mostra **Não diz nada sobre o produto**.
- **Afirmações que este roteiro usa**, e, separadas, as **Afirmações sensíveis que este roteiro usa**: as marcadas como [sensíveis](products.md#claims) no produto, que pedem cuidado.

Um ponto sem base não trava nada: você decide se a frase fica, muda ou sai. A etapa Narração avisa, acima do botão, quando o roteiro que ela vai ler tem pontos sem base ou não foi conferido como está agora ([Narração](narration.md#generate)).

A checagem vale para o roteiro e o briefing que ela leu. Salve uma edição, mude o briefing ou mude o que o próprio produto diz que precisa ser dito, e o cartão mostra **Desatualizada**; **Conferir de novo** confere o roteiro salvo e substitui a checagem anterior. É uma chamada paga pequena, pelo preço que está no botão. A checagem lê o roteiro como está salvo: enquanto o editor tiver edições que você não salvou, o botão espera e uma linha pede para salvar antes. Um roteiro que ainda não tem checagem (um que você escreveu, um anúncio escrito antes de a checagem existir, ou uma checagem que falhou) mostra **Este roteiro ainda não foi conferido**, e o botão é **Conferir afirmações**.

Um roteiro novo à espera de revisão mostra a própria checagem dentro do cartão dele, acima de **Aceitar o novo roteiro**, e aceitar o roteiro mantém essa checagem com ele. A checagem acompanha o texto que ela leu: ao aceitar um roteiro novo, a checagem do roteiro atual vai embora com o roteiro a que pertencia.

Enquanto uma checagem roda, o cartão avisa. Se a tarefa escreveu o roteiro e depois falhou na checagem, a etapa diz **O roteiro foi escrito, mas a checagem de afirmações parou**; rodar a tarefa de novo em [Tarefas](jobs.md) paga só a checagem, e pergunta antes se isso passaria de um orçamento.

A checagem não é um modelo editável: as instruções dela são fixas, então nenhuma edição faz com que ela faça vista grossa. Um ponto que a resposta liga a uma afirmação que o briefing não tem conta como sem base.

<a id="dossier-check"></a>
## A checagem do dossiê

Só um vídeo com [dossiê](dossier.md) tem, e só depois que o dossiê tem uma entrada confirmada. A cada roteiro que o modelo de texto escreve para um vídeo assim, a mesma tarefa faz uma segunda chamada, ao modelo da sua [revisão por IA](ai-providers.md#checks) e sem busca na web, que lê o roteiro e as entradas confirmadas do dossiê e lista o que o roteiro diz sobre o mundo: quem fez o quê, quando e onde, o que aconteceu, qualquer nome, data, número, causa ou recorde. Cada ponto fica ligado à entrada confirmada que o sustenta, ou a nenhuma, e a checagem diz como a frase conta aquilo: **como verdade**, **como alegação ou lenda** ("diz a lenda", "há quem diga") ou **como história**. A **Checagem do dossiê**, ao lado do roteiro, mostra o que precisa de um olhar:

- **Nenhuma entrada confirmada sustenta isto**: um ponto que nenhuma entrada confirmada diz, ou que diz mais do que a entrada dele (outra data ou número, uma palavra mais forte, um detalhe que a entrada não tem).
- **Um mito contado como fato**: um ponto que um [mito](dossier.md#marks) sustenta, contado como verdade. Conte como lenda ou alegação, ou tire.

Um ponto que um fato sustenta está certo do jeito que a frase contar, e um que a [ficção](dossier.md#story-bible) sustenta é a história que se conta. O selo diz **Tudo o que o roteiro diz tem base**, quantos pontos olhar, ou **Não diz nada sobre o mundo**. Cada ponto apontado aparece com a frase que o diz e, abaixo, o que ele afirma.

Um apontamento não trava nada: você decide se a frase fica, muda ou sai. A etapa Narração diz, acima do botão, quantos pontos foram apontados, ou que o roteiro não foi conferido como está agora ([Narração](narration.md#generate)).

Uma checagem pertence ao roteiro e às entradas confirmadas que ela leu. Salve uma edição, ou confirme, edite, remarque, rejeite ou exclua uma entrada confirmada, ou adicione uma já confirmada, e o cartão diz **Desatualizada** (uma entrada que aguarda não muda nada); **Conferir de novo** confere o roteiro salvo e substitui a checagem anterior. É uma chamada paga, pelo preço que está no botão, e fica registrada em Custos como **Checagem do dossiê**. Enquanto o editor tem edições não salvas, o botão espera. Um dossiê sem entrada confirmada não tem com o que conferir, e o cartão diz isso.

Um roteiro novo esperando revisão mostra a própria checagem dentro do cartão dele, e aceitar o roteiro leva essa checagem junto. Se a tarefa escreveu o roteiro e depois falhou na checagem, a etapa diz **O roteiro foi escrito, mas a checagem do dossiê parou**; rodar a tarefa de novo em [Tarefas](jobs.md) paga só a checagem. Uma [versão em outro idioma](#versions) não é conferida quando é adaptada: confira à mão.

A checagem não é um modelo: as instruções dela são fixas, então nenhuma edição a faz olhar para o outro lado. Entradas que aguardam ou foram rejeitadas, e as páginas de onde as entradas vieram, nunca são enviadas.

<a id="script-check"></a>
## A revisão do roteiro

A **Revisão do roteiro**, ao lado do texto, faz o modelo da sua revisão por IA ler como o roteiro se sustenta e soa, frase por frase, e deixar notas que você pode dispensar ou mandar de volta a quem escreve. Ela não julga fatos. Está em todo vídeo, roda quando você pede, e sozinha onde você ligou: veja [Revisões por IA do seu trabalho](ai-reviews.md).

<a id="details"></a>
## De onde ele veio

**Detalhes** lista o provedor, o modelo de IA, o modelo de roteiro e a versão dele, os tokens usados e quando o roteiro foi gerado. **Mostrar prompt** mostra as instruções e o prompt exatamente como foram enviados. Um novo roteiro à espera de revisão tem os próprios detalhes. Um roteiro que [você escreveu](#own) diz isso no lugar deles: nenhum modelo de IA foi usado.

<a id="music"></a>
## O prompt de música

Na aba **Música**, **Gerar prompt de música** pede ao modelo de texto um prompt para a música do vídeo, a partir do **modelo de prompt de música**, do canal, da ideia e do roteiro. Com o vídeo já [narrado](narration.md), o modelo de texto recebe também o momento em que cada frase é falada e a duração do vídeo, e o prompt pode dizer em que tempos a música sobe, se contém e se acalma; antes disso, diz mais ou menos em que altura do vídeo. Se você o gerou antes da narração, gere de novo depois dela. O preço no botão conta o roteiro. Edite o prompt e **Salve** (**Salvar** e **Descartar alterações** ficam desligados até algo mudar); **Gerar de novo** o substitui, inclusive as edições salvas, e o texto não pode ser editado enquanto o novo é escrito. Faça a música a partir dele logo abaixo ([Música a partir do prompt](#generated-music)), ou **Copie** o prompt para uma ferramenta que você tenha direito de usar e importe a faixa na aba Mídia do editor.

<a id="generated-music"></a>
## Música a partir do prompt

Abaixo do prompt, escolha quem compõe em **Composta por**, cada um com quanto custa uma faixa, e então **Gerar música**:

- **ElevenLabs Music**, o padrão, compõe uma faixa instrumental a partir do prompt salvo, com a duração da narração (de 3 segundos a 10 minutos). Precisa de uma chave da ElevenLabs com a permissão **Music** num plano pago da ElevenLabs ([Como obter cada chave de API](get-api-keys.md#elevenlabs)), e é calculado por minuto de música.
- **Lyria (Google)** compõe a partir do prompt na sua chave do Gemini, a US$ 0,10 por faixa, seja qual for a duração. O Lyria faz músicas de uns 45 segundos a 5 minutos, então só aparece para uma narração de até 4 minutos e 45 segundos (todo Short); para uma mais longa ele fica apagado, com esse motivo. Para uma narração de menos de 45 segundos, o Bardo pede uma música de 45 segundos e a encerra junto com o vídeo, com um fade. O Lyria lê a duração e o "instrumental" do prompt, não de um ajuste, então o Bardo pede os dois por escrito.

Faça a narração primeiro. Roda como tarefa, e uma faixa que passaria do orçamento do provedor pergunta antes ([Custos e orçamentos](costs.md)).

A faixa nova espera no cartão, marcada como **Faixa nova**, com a duração e o modelo. Uma faixa do Lyria pode vir diferente do pedido; ela já foi paga, então nunca é jogada fora. A revisão marca a faixa:

- **Mais curta que o vídeo** quando ela acaba mais de alguns segundos antes da narração (cinco segundos, ou um décimo de um vídeo muito curto).
- **Pode ter voz** quando o que o Lyria escreveu junto diz que ela é cantada (uma letra, ou uma descrição da música com voz). Uma faixa assim só pode ser usada depois que você a **Ouve**.

Enquanto uma faixa marcada espera sem ser ouvida, o Bardo não compõe outra: ouça-a ou descarte-a antes, para que uma faixa paga nunca seja jogada fora sem ser ouvida.

**Ouça** e então:

- **Usar esta faixa** coloca a faixa na trilha de música (A2) desde 0:00, abaixada sob a narração como o seu corte já faz, no lugar da faixa gerada usada antes. A música que você mesmo colocou fica. Todo corte feito depois (o primeiro corte, ou um corte que recomeça depois de cenas ou narração novas) já começa com a faixa em uso. Uma faixa mais longa que o corte para no fim do corte, sumindo nos últimos dois segundos. Se o corte crescer depois, escolha **Usar esta faixa** de novo para ajustá-la à nova duração.
- **Descartar** apaga a faixa.

**Gerar outra** faz uma faixa nova, que toma o lugar da que espera revisão; a faixa em uso fica até você usar outra. Uma faixa usada é um arquivo de mídia do projeto, então também aparece na aba Mídia do editor ([O editor](editor.md)), onde dá para colocá-la de novo à mão. Uma faixa esperando revisão não aparece.

Cada faixa guarda o prompt, a duração pedida, o modelo, o que o Lyria escreveu junto e a tarefa que a fez. A ElevenLabs assina as faixas dela com credenciais de conteúdo C2PA, que dizem que elas foram feitas por IA; o Google marca toda faixa do Lyria com a marca d'água SynthID, e o cartão diz isso. Uma tarefa que falhou mostra o motivo dado pelo provedor. Os da ElevenLabs: plano sem acesso ao Music, chave sem a permissão Music, créditos esgotados ou um prompt recusado (por exemplo, um que cita um artista; a ElevenLabs sugere outra redação).

Uma faixa composta enquanto o Bardo [adiantava](run-ahead.md#extras) o vídeo entra sob a voz sem esperar o seu sim, e traz **Não visto** ao lado do título, com **Marcar como visto**, até você olhar.

<a id="versions"></a>
## Versões em outros idiomas

Na aba **Outros idiomas**, **Versões em outros idiomas** ([mostrar](bardo:show/videos/script#script-versions)) faz o mesmo vídeo de novo para outro canal seu com outro idioma ou país, como um canal em inglês para os Estados Unidos e um em português para o Brasil. Antes, o vídeo precisa da narração e das cenas planejadas nessa narração. Cada canal possível aparece com o idioma, o país e o narrador (o narrador padrão do canal) e quanto custa a adaptação; **Fazer versão** inicia o job.

O modelo de texto adapta em vez de traduzir, a partir do **modelo de localização** ([Modelos de prompt](templates.md#kinds)): expressões, unidades, moedas, datas e referências do novo país, com os fatos mantidos e cada frase com mais ou menos o mesmo tempo de fala. Ele responde com um título e uma frase adaptada para cada frase da narração, para que cada cena siga a sua frase; qualquer outra resposta faz a tarefa falhar e nada é criado. Só então a versão começa como um projeto desse canal, com:

- o roteiro e o título adaptados, para você revisar e editar como qualquer roteiro;
- o [texto de abertura na tela](editor.md#opening-text), também adaptado, quando o original mostra um;
- cópias do plano de cenas (imagens e clipes atuais, prompts e modelos de vídeo escolhidos) e das mídias e músicas geradas do projeto, cada uma com a sua origem;
- o que o corte fazia com elas, para quando as cenas forem posicionadas ([Posicionar as cenas numa versão](scenes.md#place)).

Os arquivos são copiados para a pasta da própria versão, então remover um projeto nunca mexe no outro. Narração, legendas, metadados, miniatura, capítulos, renderizações e publicações não são copiados: a versão faz os seus, para o seu público, como o YouTube espera de conteúdo reaproveitado. A versão mantém o formato do original, Short ou longo. Só a adaptação é cobrada, no novo projeto ([Custos](costs.md)).

Um canal tem uma versão de cada vídeo; depois de feita, ela aparece em **Versões feitas** com **Abrir**. Na versão, a etapa Roteiro diz de qual vídeo ela é versão, e **Gerar de novo** adapta as frases do original outra vez, com **O que deve mudar** quando você preenche o campo; a nova adaptação aguarda revisão como qualquer roteiro novo. Remover o original mantém as versões.
