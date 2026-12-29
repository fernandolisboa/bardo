---
id: ai-reviews
title: Revisões por IA do seu trabalho
group: production
---

# Revisões por IA do seu trabalho

O Bardo pode revisar o que foi feito para um vídeo e dizer o que deixaria aquilo melhor. É mais uma opinião: ela não muda nada, não trava nada e não começa nada pago. Você lê cada nota e decide.

Ela revisa sete coisas: o **roteiro**, na etapa [Roteiro](bardo:go/videos/script), o **plano de cenas** e as **imagens** desenhadas a partir dele, na etapa [Cenas](bardo:go/videos/scenes), os **clipes** delas, na etapa [Clipes](bardo:go/videos/clips), as **entradas que uma pesquisa escreveu** em um [dossiê](bardo:go/videos/dossier), e os **textos do post**, na etapa [Publicar](bardo:go/videos/publish), lidos pelo modelo da sua [revisão por IA](ai-providers.md#checks); e a **narração**, na etapa [Narração](bardo:go/videos/narration), comparada com o roteiro palavra por palavra. O que o roteiro afirma é conferido por outras: a [checagem do dossiê](script.md#dossier-check) e a [checagem de afirmações](script.md#claims) de um anúncio.

<a id="script"></a>
## A revisão do roteiro

**Pedir revisão da IA**, em **Revisão do roteiro**, ao lado do texto ([mostrar](bardo:show/videos/script#script-check)), envia o roteiro em frases numeradas, com o título, o ângulo, a duração e o idioma do vídeo. O modelo procura:

- uma abertura que não dá motivo para ficar;
- partes fora de ordem, ou um fio que se perde;
- a mesma ideia dita duas vezes;
- trechos que arrastam;
- frases difíceis de falar ou de seguir de ouvido;
- algo que o título ou o roteiro promete e nunca entrega;
- um final que para antes da hora ou se estica;
- texto com cara de escrito por IA.

**Ela não julga fatos.** O cartão diz isso, e avisa quando nada mais confere os fatos: um vídeo sem [dossiê](dossier.md), ou com um dossiê ainda sem entrada confirmada. Um roteiro sem notas não é um roteiro verdadeiro.

Uma [versão em outro idioma](script.md#versions) é lida ao lado do roteiro de onde foi adaptada, e o modelo procura também sentido perdido ou trocado, expressões traduzidas ao pé da letra, e unidades, datas ou nomes que ficaram como estavam.

O botão diz o preço, com o modelo que vai revisar ao lado. A revisão lê o roteiro como está salvo, então salve as edições antes. Ela roda como uma tarefa própria ([Tarefas](jobs.md)), uma por vez em cada vídeo: se falhar ou se você cancelar, o roteiro e a tarefa dele ficam como estavam.

<a id="scene-plan"></a>
## A revisão do plano de cenas

**Pedir revisão da IA**, atrás do botão **IA** da barra acima das cenas ([mostrar](bardo:show/videos/scenes#scene-plan-check)), lê os prompts de imagem antes de qualquer desenho, quando um erro custa uma frase e não uma imagem. Cada um vai com o que a cena diz e por quanto tempo, o lugar, quem aparece e como ela é filmada; junto vão o [estilo](scenes.md#style) do vídeo, as descrições das pessoas e dos lugares que voltam e os nomes que o seu [dossiê](dossier.md) confirmou. O modelo procura:

- prompt que não mostra o que a cena diz;
- duas cenas seguidas que ficariam iguais;
- personagem, coisa ou lugar descrito de dois jeitos;
- prompt que pede texto, ou algo que os modelos de imagem fazem mal;
- uma mesma imagem por tempo demais enquanto a narração segue adiante. Quando a [checagem de ritmo](editor.md#pacing) do editor lista essa cena, só ela diz isso.

Ela lê palavras, não imagens: o que sai de um prompt bom ainda pode vir errado, e para isso existe a [revisão das imagens](#pictures). Cenas compostas e mídia encontrada não têm prompt para revisar.

**As notas ficam com a cena**, logo acima do prompt de imagem; a linha e o cartão dela dizem quantas são e quantas são graves. Uma nota que compara duas cenas fica em uma delas e tem **Ver a cena N** para a outra. **Editar prompt** abre o prompt para você mudar: nada é reescrito por você.

**Editar uma cena apaga as notas dela**, e as notas que comparavam outra cena com ela. Mudar a descrição de alguém ou de um lugar apaga as das cenas em que aparecem. As outras cenas mantêm as suas, e **Revisar o que falta** lê só os que você mudou. **Pedir outra revisão de todos**, quando todos já foram lidos, envia todos. Um plano novo começa sem notas.

Um plano longo vai de 40 em 40 cenas, e cada resposta é guardada antes de pedir a próxima: uma revisão que para no meio continua com o que falta. O preço de **Gerar imagens** não muda; a revisão tem o dela. As cenas a desenhar cujo prompt tem uma nota grave aberta aparecem embaixo dele, e você pode desenhar mesmo assim. Quando toda cena já tem imagem, um plano que nunca foi revisado não recebe mais a oferta.

<a id="pictures"></a>
## A revisão das imagens

**Pedir revisão da IA**, atrás do mesmo botão quando já há imagens ([mostrar](bardo:show/videos/scenes#picture-check)), envia as imagens desenhadas, seis por vez e reduzidas (1.024 pixels no lado maior), cada uma com o que a cena diz, o prompt de que foi desenhada, o lugar, quem aparece e os retratos usados no desenho. A imagem em uso e uma nova à sua espera são lidas do mesmo jeito. O modelo procura:

- imagem que não mostra o que a cena diz;
- número errado de pessoas, membros, dedos ou coisas;
- rosto, mão ou objeto deformado;
- texto quebrado ou solto;
- marca d'água ou logotipo;
- personagem diferente do retrato;
- algo fora do tempo ou do lugar da história.

Cenas compostas, mídia encontrada e o que você importa não são enviados. Nada é dito sobre a aparência do produto de um anúncio: [essa conferência é sua](scenes.md#product-check).

**As notas ficam com a cena.** A linha e o cartão dela dizem **Para olhar**, com quantas notas são e quantas são graves, e o botão **IA** acima das cenas conta as que ainda estão abertas. Escolha a cena para ler as notas embaixo da imagem. Uma imagem nova que espera por você continua com **Revisar**: essa escolha é sua. Uma nota da imagem em uso tem **Mudar esta imagem**, que abre o [chat da cena](scenes.md#chat) com a nota escrita: mude as palavras e envie se concordar. Aperte em outra nota para pedir as duas em uma mudança só. [Desenhar de novo](scenes.md#redraw) está onde sempre esteve. Nenhum dos dois começa sozinho.

**Cada imagem é paga uma vez.** As notas pertencem àquela imagem: uma desenhada de novo começa sem nenhuma, e é a única que **Pedir revisão das imagens novas** envia. Uma revisão que para no meio guarda as notas já feitas, e rodar de novo lê só o que falta. **Pedir outra revisão de todas**, quando todas já foram lidas, envia todas.

Em [Clipes](clips.md#animate), as cenas cuja imagem tem uma nota grave aberta aparecem ao lado do preço de animar. Você pode animar mesmo assim.

**Quem revisa imagens e clipes**, em [Configurações › Quem faz o trabalho](bardo:show/settings/work#picture-check-model), escolhe o **modelo principal** da sua revisão por IA (o padrão) ou o **modelo rápido** do mesmo provedor, mais barato, que deixa passar mais coisa. O [plano Google AI](google-plan.md) não recebe imagens: a revisão vai para a chave do Gemini quando você permite, ou para antes de enviar qualquer coisa.

<a id="clips"></a>
## A revisão dos clipes

**Pedir revisão da IA**, atrás do botão **IA** da barra na etapa Clipes ([mostrar](bardo:show/videos/clips#clip-check)), olha **cinco quadros de cada clipe**, espalhados pelo trecho que toca, ao lado da imagem de onde o clipe partiu e do movimento que você pediu. Vão até quatro clipes por vez. O modelo procura:

- rosto, corpo ou coisa que muda de um quadro para outro;
- pessoas ou coisas que aparecem, somem ou se fundem;
- movimento diferente do pedido;
- quadro que foge da imagem de onde partiu;
- texto que se desfaz.

**Ela vê quadros, não o vídeo.** Um defeito entre dois quadros, um tranco ou uma velocidade errada passam sem ela ver, e a linha diz isso. Reproduza um clipe antes de usar: um clipe sem notas não é um clipe sem defeitos.

O seu computador tira os quadros, sem custo, quando os clipes estão para ser enviados, e joga fora quando a revisão acaba. Só os quadros e as imagens ao lado deles são enviados, nunca o clipe. Um [clipe em câmera lenta](clips.md#stretch) é olhado como ele toca.

**O que ela lê.** Um clipe em uso e um novo à sua espera, um clipe que você [editou](clips.md#chat) e as [pontes de IA](editor.md#bridge) que esperam na linha do tempo. Cenas compostas, mídia encontrada, o que você importa e tomadas interpretadas não são lidos. Se o produto de um anúncio continua igual, [quem confere é você](clips.md#product-check).

**As notas ficam com a cena**, como nas imagens: a linha e o cartão dela dizem quantas são e quantas são graves, e **Para olhar** quando nada mais espera por você ali. **Mudar este clipe** abre o [chat da cena](clips.md#chat) sobre o clipe com a nota escrita, sem enviar. O chat muda o clipe em uso, então use o clipe novo primeiro para mudá-lo ali. As notas de uma ponte ficam embaixo dela, no editor, enquanto ela espera, e a faixa dela sobre o corte mostra quantas são.

**Cada clipe é pago uma vez.** As notas pertencem àquele clipe: um novo começa sem nenhuma, e é o único que **Pedir revisão dos clipes novos** envia. Um [rascunho](clips.md#drafts) é lido uma vez: a versão final é o mesmo clipe em tamanho cheio, mostra o que foi dito do rascunho e não é lida de novo sozinha. **Pedir outra revisão de todos** lê tudo, as versões finais também.

**Quem revisa imagens e clipes** escolhe o modelo dos dois, e o [plano Google AI](google-plan.md) também não recebe quadros: veja [A revisão das imagens](#pictures).

<a id="notes"></a>
## As notas

Uma nota do roteiro cita a frase de que trata, uma nota de prompt fica acima dele, e uma nota de imagem ou de clipe fica embaixo. Cada uma diz o que está errado, por que importa e o que resolveria, e é **Grave** ou **Leve**. Uma nota sobre o roteiro inteiro, ou cuja frase o modelo errou, fica como **Sobre o roteiro todo**. **Nada a apontar** quer dizer que o modelo não tinha notas.

Com mais de cinco abertas, as notas leves ficam recolhidas em uma linha sob as graves; selecione a linha para ler.

- **Dispensar** tira a nota da frente. A linha com quantas foram dispensadas, sob a lista, abre todas, e **Trazer de volta** desfaz.
- **Escrever de novo com estas notas** envia o roteiro e as notas ainda abertas, as recolhidas também, ao modelo que escreve, e ele escreve o roteiro inteiro de novo. Valem as mesmas regras de qualquer escrita do roteiro: o dossiê, ou o briefing de um anúncio. O roteiro novo espera [a sua revisão](script.md#review) ao lado do atual, e o botão diz o preço.

A revisão pertence ao texto que ela leu. Mude o roteiro e o cartão diz **Desatualizada**: as notas ficam para você ler, nada é enviado sozinho, e **Pedir outra revisão da IA** lê o roteiro como ele está agora. Mudar quem faz a sua revisão por IA não deixa nenhuma desatualizada; o cartão diz qual modelo a fez e quando.

Um roteiro novo à espera de revisão tem a própria revisão por IA dentro do cartão dele. Aceitar o roteiro leva essa revisão junto.

<a id="dossier"></a>
## A revisão das entradas de um dossiê

Uma [pesquisa](dossier.md#research) lê páginas da web, guarda notas, e as entradas são escritas a partir dessas notas. **Pedir revisão da IA**, em **Revisão das entradas**, atrás do botão **IA** da barra acima da aba **Entradas** ([mostrar](bardo:show/videos/dossier#dossier-check)), envia cada entrada que aguarda você ao lado das notas das passadas de onde ela veio. O modelo diz de cada uma:

- **Confere com a pesquisa**: nada a apontar;
- **As notas da pesquisa dizem outra coisa**: elas dizem menos do que a entrada, ou algo diferente;
- **Não está nas notas da pesquisa**: nenhuma delas sustenta o que ela diz;
- **Número, data ou nome diferente**: um número, uma data, um lugar ou um nome não é o das notas da pesquisa;
- **Contradiz outra entrada**: duas entradas não podem ser verdade juntas. A nota fica nas duas linhas e cita a outra entrada; dispense uma vez só;
- **Mito marcado como fato**: as notas contam aquilo como lenda, boato ou afirmação contestada.

**Ela lê as notas da pesquisa, não as páginas.** Se a pesquisa leu uma página errado, esta revisão não percebe, e o cartão diz isso. Para conferir a página, abra a fonte da entrada.

O que ela encontra é uma **nota da IA**, diferente das notas da pesquisa. Ela fica embaixo da entrada e pode ser dispensada e trazida de volta como qualquer outra. O filtro **Com notas da IA** lista só essas entradas. Nada é confirmado, rejeitado ou mudado: **Confirmar** funciona em uma entrada com nota como em qualquer outra. Só [**Confirmar todas as que aguardam**](dossier.md#review) pula as entradas com uma nota grave da IA ainda aberta, e diz quantas. As que só têm notas leves são confirmadas, e ele diz quantas antes de você responder.

- **O que ela lê.** As entradas que uma pesquisa escreveu e que aguardam você, e as que o Bardo confirmou ao [adiantar](run-ahead.md) e você ainda não viu. Uma entrada que você digitou ou editou veio de você, não de uma nota, então não é lida; a que você edita perde a nota. Ficção também não é lida.
- **Uma pesquisa grande** vai em grupos de até 40 entradas, cada um só com as notas de que elas precisam. Cada resposta é guardada antes de pedir a próxima, então rodar de novo pelas [Tarefas](jobs.md) uma revisão que parou paga só o que falta.
- **Depois de outra pesquisa**, o botão lê as entradas que faltam e diz quantas são. Quando não falta nenhuma, **Pedir outra revisão da IA** lê todas.
- **As notas da pesquisa ficam no computador onde ela rodou.** Em um vídeo que veio em um pacote, ou em uma versão em outro idioma, as entradas estão lá e as notas da pesquisa não: o cartão diz isso e não oferece a revisão. O que uma revisão já tinha dito vem com o pacote, e o cartão ainda mostra quando ela foi feita.

<a id="narration"></a>
## A revisão da narração

O cartão **Revisão da narração**, sob o player da etapa [Narração](bardo:go/videos/narration) ([mostrar](bardo:show/videos/narration#narration-check)), compara o que se ouve na narração com o roteiro que ela leu. Nenhum modelo de texto lê isso: as palavras são escritas pelo provedor que você escolheu em [Transcrição](ai-providers.md#transcription) e comparadas no seu computador. O cartão diz quem ouviu. Ela encontra:

- palavras do roteiro que **não foram ditas**, ou foram **ditas de outro jeito**;
- palavras **ditas duas vezes**, e palavras que **não estão no roteiro**;
- uma frase **cortada**;
- um **silêncio longo** dentro de uma frase.

Cada nota traz o tempo, o que o roteiro diz e o que se ouviu. **Tocar daqui** começa um segundo antes, e o mesmo botão pausa, para você julgar de ouvido: quem transcreve também ouve errado. Um número, uma abreviação ou uma palavra com hífen escritos de um jeito e falados de outro ("1943", "US$ 5", "Dr.") não viram nota, e um nome escrito de outra forma é só **Leve**.

**Quanto custa.** Uma narração lida por uma voz do Google já foi ouvida, quando o tempo das palavras foi marcado: nada é enviado. Uma feita antes de esta revisão existir, uma lida pela ElevenLabs, uma importada ou uma captura é ouvida uma vez, cobrada pela duração, com o preço no botão e o provedor ao lado. Uma narração longa vai em partes, e cada parte ouvida fica guardada: uma revisão que para no meio continua dali, e nada é pago duas vezes.

A revisão pertence àquela narração. Gere ou importe outra e o cartão diz **Desatualizada**. Se só o roteiro mudou, a narração continua comparada com o texto que ela leu, e o cartão diz isso.

Para resolver algo, gere a narração de novo ou importe outra gravação: as duas trocam a narração inteira.

<a id="post-texts"></a>
## A revisão dos textos do post

**Pedir revisão da IA**, na seção **Revisão dos textos do post**, sob os campos de uma rede ([mostrar](bardo:show/videos/publish#publish-texts-check)), lê em um só pedido tudo o que acompanha o vídeo no post: o título, a descrição e as tags de cada rede, o texto da [miniatura](uploading.md#thumbnail) com a imagem dela, e os [capítulos](uploading.md#chapters). Junto vai o que é dito no vídeo. Só é lido o que existe, e a seção lista o que será lido. O modelo procura:

- um título ou uma miniatura que promete o que o vídeo não entrega;
- título e miniatura que dizem a mesma coisa;
- uma primeira linha que desperdiça o que a rede mostra antes do *mais*;
- tags que não são sobre o vídeo;
- um capítulo com nome de outra coisa que não o que é dito ali;
- um tom que não combina com a rede;
- erros de ortografia, gramática ou escolha de palavras;
- texto de miniatura difícil de ler em tamanho pequeno.

Ela não julga tamanho nem quantidade de tags, que o Bardo já conta, nem as afirmações de um anúncio, que têm [a própria checagem](uploading.md#ad-review), nem as políticas das redes. Os créditos, o rodapé e o aviso de IA que o Bardo acrescenta não são lidos.

Cada nota fica onde está o texto dela: sob os campos da rede, no cartão da miniatura ou sob os capítulos. Uma nota sobre todos os textos juntos aparece sob cada rede, com um título próprio, e fica desatualizada quando qualquer um deles muda. **Editar** leva ao campo, e **Dispensar** tira a nota da frente. Nada é reescrito por você. As [revisões de exportação e de envio](uploading.md#review) dizem quantas notas estão abertas; elas não esperam por isso, e não há nada para marcar.

**Só fica desatualizado o que você muda.** Edite a legenda do TikTok e as notas do YouTube continuam valendo. A miniatura é lida junto com o título do YouTube, então mudar esse título deixa as duas desatualizadas. Mudar o que é dito no vídeo deixa todas desatualizadas. Pedir outra revisão lê todos os textos de novo.

A revisão lê os textos como estão salvos. Quando quem revisa é o [plano Google AI](google-plan.md), o texto da miniatura é lido sem a imagem, porque esse plano não recebe imagens, e a seção diz isso.

Para um lote de cortes, um botão só revisa os textos de todos: veja [Agendar os posts de todos](highlights.md#posting).

<a id="by-itself"></a>
## Revisões que começam sozinhas

Toda revisão fica desligada até você pedir. Marque **Pedir revisão da IA para cada roteiro novo**, **Pedir revisão da IA para cada plano de cenas novo**, **Pedir revisão da IA para cada imagem nova** ou **Pedir revisão da IA para cada clipe novo** em **Revisões que começam sozinhas**, nos padrões de produção de um [canal](channels.md#defaults), e cada roteiro escrito para os vídeos dele é revisado quando a escrita termina, cada plano de cenas, quando o planejamento termina, cada imagem, quando o desenho termina, e cada clipe, com as pontes, quando a tarefa dele termina. **Pedir revisão da IA para as entradas de cada pesquisa** faz o mesmo com as entradas que uma pesquisa escreve, **Comparar cada narração nova com o roteiro** quando uma narração é gerada, importada ou tirada de uma captura, e **Pedir revisão da IA para cada novo conjunto de textos do post** quando o Bardo escreve os metadados de um vídeo. Nas configurações de um vídeo, o mesmo grupo, com nomes mais curtos, segue o canal ou responde só por aquele vídeo; um vídeo avulso também responde ali.

- O preço entra na estimativa do roteiro, do plano de cenas, das imagens, dos clipes, da pesquisa, da narração ou dos metadados, então você vê os dois antes de começar.
- Ela só começa quando esse trabalho termina bem, e só se ainda cabe no [teto de gasto](projects.md#mode) do vídeo e no orçamento do provedor que revisa. Quando não cabe, ou quando esse provedor está sem chave, ela não começa, e o lugar das notas diz por quê. Nada é perguntado no meio do seu trabalho, e nada fica travado.
- Editar ou aceitar um roteiro, editar uma cena, escolher entre duas imagens ou dois clipes, editar ou confirmar uma entrada, ou editar um post, uma miniatura ou um capítulo, não começa nada.
- Um vídeo que o Bardo [adianta](run-ahead.md) também é revisado. Ele não espera pela revisão nem para nas notas: a lista do que você não viu diz quantas estão abertas.

As opções vão com o canal no [arquivo de configurações](backup.md#settings-file), e as revisões de um vídeo com o backup e o pacote dele. Uma versão em outro idioma começa sem nenhuma.
