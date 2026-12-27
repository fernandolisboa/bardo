---
id: templates
title: Modelos
group: production
place: templates
tour: templates
---

# Modelos

Os modelos são os prompts que o Bardo envia à IA. Mude um para mudar como o Bardo escreve roteiros, planeja cenas, redige prompts de música ou prepara publicações, para todos os canais de um projeto, ou de todos. Eles ficam em [Modelos](bardo:go/templates). [Mostre a tela para mim](bardo:tour/templates).

<a id="kinds"></a>
## Tipos de modelo

Há um modelo para cada tipo de geração. A lista ao lado os mostra em dois grupos, **Para vídeos** e **Para anúncios** (os tipos de anúncio e o prompt de conceito); escolha um para editá-lo:

- **Roteiro**: o roteiro do vídeo, construído para o formato dele ([Roteiro](script.md#shape)). O roteiro de um anúncio vem do modelo Roteiro de anúncio.
- **Prompts de imagem**: o plano de cenas e o prompt de imagem de cada cena ([Cenas e imagens](scenes.md#plan)).
- **Prompt de música**: o prompt para a sua ferramenta de música ([Roteiro](script.md#music)).
- **Metadados**: o título, a descrição e as tags de cada rede, na etapa Publicação. Os de um anúncio vêm do modelo Metadados de anúncio.
- **Miniatura**: o texto da miniatura do YouTube de um vídeo longo e o prompt do fundo dela ([Miniatura](uploading.md#thumbnail)).
- **Capítulos**: os capítulos do YouTube de um vídeo longo, a partir das frases da narração ([Capítulos](uploading.md#chapters)).
- **Versão localizada**: o roteiro de uma versão, adaptado frase por frase para outro idioma ou país ([Versões em outros idiomas](script.md#versions)). Além dos dados do canal de destino, ele lê `{{source_language}}`, `{{source_country}}`, o título original e as frases numeradas.
- **Prompt de aparência**: o prompt de imagem da aparência desenhada de uma persona, a partir da sua descrição ([A aparência](personas.md#look)). Ele lê `{{persona}}` e `{{look_description}}`, e precisa continuar recusando pessoas reais.
- **Prompt da tomada**: o prompt que um modelo de tomada recebe para uma tomada de uma captura ([O prompt da tomada](capture.md#take-prompt)). Ele lê `{{look}}`, `{{set}}`, `{{words}}` e `{{instruction}}`: o que o modelo faz com o modo da tomada, que o prompt deve manter.
- **Chat da cena**: as respostas do chat de uma cena, que faz uma pergunta ou propõe opções para a imagem ou o clipe da cena ([Cenas e imagens](scenes.md)).
- **Cortes**: como os melhores momentos de um vídeo de origem são procurados ([Encontrar cortes](highlights.md#find)). Além do nome e do nicho do canal, ele lê `{{source_title}}`, `{{source_sentences}}` (o que é dito, numerado, na hora que um pedido cobre), `{{highlight_count}}`, `{{highlight_length}}`, `{{looking_for}}` e `{{highlights_to_avoid}}` (o que você manteve, marcou, mudou ou descartou). A nota que vem depois não é um modelo.
- **Ângulos de anúncio**: os ângulos de anúncio propostos para um produto em um canal ([Ângulos de anúncio](products.md#angles)). Além dos dados do canal, ele lê `{{product}}`, `{{product_audience}}`, `{{product_claims}}` (as afirmações confirmadas, numeradas), `{{product_notes}}`, `{{ad_frameworks}}`, `{{angles_to_avoid}}` e `{{angle_count}}`. Depois das instruções o Bardo sempre acrescenta as regras de todo anúncio, que nenhuma edição tira: dizer só o que as afirmações numeradas dizem; não inventar depoimento, avaliação, nota, número de clientes, prêmio ou menção na imprensa; não dizer prazo nem escassez que as notas do anunciante não dizem; nunca apresentar uma pessoa desenhada como cliente, médico ou especialista de verdade; nunca mostrar o logo de outra marca nem copiar o anúncio de um concorrente.
- **Roteiro de anúncio**: o roteiro de um anúncio ([Roteiro](script.md#write)). Além dos dados do canal, do tema e de `{{target_length}}` (2 segundos a menos que a duração do anúncio), ele lê `{{product}}` (nome, tipo e resumo), `{{product_concept}}` (se o produto existe ou é um conceito), `{{ad_segment}}` (com quem o anúncio fala), `{{ad_hook}}` (as primeiras palavras do ângulo), `{{ad_framework}}` (o formato do anúncio e os passos dele), `{{brief_claims}}` (as afirmações da etapa Briefing, numeradas), `{{offer}}`, `{{call_to_action}}`, `{{must_say}}` e `{{never_say}}`. Depois das instruções dele, o Bardo sempre acrescenta as regras de todo anúncio, como nos ângulos de anúncio, e, num produto do tipo *ideia*, as regras de um conceito: falar dele como uma ideia, nunca dizer nem dar a entender que dá para comprar, encomendar, baixar ou usar hoje, e não dizer preço nem "compre agora", a menos que a sua própria chamada para ação diga. Uma edição que tire `{{brief_claims}}` ou `{{never_say}}` não deixa de enviá-los: o Bardo acrescenta as afirmações do briefing e o que nunca pode ser dito depois do prompt. A [checagem de afirmações](script.md#claims) que lê o roteiro depois não é um modelo.
- **Metadados de anúncio**: o post de cada rede de um anúncio, na etapa Publicação ([Antes de um anúncio ir ao ar](uploading.md#ad-review)). Além dos dados do canal, do tema, de `{{script}}` e de `{{networks}}`, ele lê `{{product}}`, `{{product_concept}}`, `{{ad_hook}}`, `{{brief_claims}}`, `{{offer}}`, `{{call_to_action}}` e `{{link}}` (para onde o anúncio leva o espectador, vindo da etapa Briefing). Depois das instruções dele, o Bardo sempre acrescenta as regras de todo anúncio e, num produto do tipo *ideia*, as regras de um conceito; as afirmações do briefing e o que nunca pode ser dito são sempre enviados, mesmo numa edição que tire `{{brief_claims}}`. A checagem dos textos do post que vem depois não é um modelo.
- **Plano de cenas de anúncio**: o plano de cenas de um anúncio ([As cenas de um anúncio](scenes.md#ad)), no lugar do modelo de prompts de imagem. Além do que aquele lê (os dados do canal, `{{visual_style}}`, o tema, `{{narration_sentences}}` e `{{frame_shape}}`), ele lê `{{product}}`, `{{product_concept}}`, `{{call_to_action}}`, `{{product_images}}` (as imagens do produto, numeradas a partir de 0, com o que cada uma é e o formato dela) e `{{scene_kinds}}` (os tipos que uma cena deste anúncio pode ter, conforme as imagens do produto). Depois das instruções dele, o Bardo sempre acrescenta as regras de todo anúncio e as regras das cenas de um anúncio: só os tipos listados, só a última cena como cartão final, nada do produto desenhado ou redesenhado numa foto do produto ou no cartão final, nenhuma outra marca, logo ou pessoa real numa imagem desenhada, e nenhum texto, legenda ou marca d'água na imagem além do nome do próprio produto nele. Uma edição que tire `{{product_images}}` ou `{{scene_kinds}}` não deixa de enviá-los: o Bardo acrescenta os dois depois do prompt.
- **Prompt de conceito**: o prompt de imagem da imagem de conceito de um produto do tipo *ideia* ([Uma imagem de conceito para uma ideia](products.md#concept)). Ele lê `{{product}}` e `{{product_audience}}`. Depois das instruções dele, e de novo depois do prompt, o Bardo sempre acrescenta uma instrução que nenhuma edição tira: desenhar um produto original, sem marca, logo ou identidade visual que já existam, e sem nenhum texto. O gerador de imagens recebe o mesmo aviso depois do prompt do Claude.

<a id="project"></a>
## Do projeto ou global

Cada tipo tem um modelo global, e um projeto pode ter o seu. Na entrada **Modelos** de um projeto, a tela diz qual o projeto usa: **Modelo próprio deste projeto**, ou **Modelo global** quando ele não tem um seu. Salvar o modelo global muda ele em todo projeto que o usa, então o Bardo lista esses projetos e pergunta antes. **Tornar próprio deste projeto** dá ao projeto um modelo seu daquele tipo, começando como cópia da versão mais recente do global; a partir daí as gerações do projeto usam esse, e o global continua como está para os outros projetos. As gerações feitas antes ficam com a versão que usaram. A aba **Modelos** da [Biblioteca global](global-library.md) edita os modelos globais. Os vídeos de um canal usam os modelos do projeto do canal.

<a id="versions"></a>
## Versões

Cada vez que você salva, entra uma versão, numerada em ordem; a mais nova é a **Atual** e é a que as gerações usam. As versões ficam listadas abaixo do nome do modelo, da mais nova para a mais antiga, e as anteriores continuam ali: escolha uma para carregar o texto dela no editor, e salve para torná-la a atual de novo. Cada geração registra a versão que usou, então os **Detalhes** de um roteiro dizem qual versão o escreveu.

Quando uma atualização do Bardo melhora um padrão que você nunca mudou, o padrão novo entra como a próxima versão. Um modelo que você editou fica como você deixou; **Carregar o padrão do Bardo** mostra o que mudou.

<a id="fields"></a>
## Instruções e prompt

Um modelo tem duas partes, cada uma com até 8.000 caracteres:

- **Instruções**: as regras fixas, como o papel, o tom e o formato da resposta.
- **Prompt**: a tarefa em si, com os dados do projeto colocados por meio de variáveis. Ele não pode ficar vazio.

Enquanto você está num deles, uma dica embaixo diz para que ele serve. O que são as variáveis está no menu do botão de ajuda, no alto da tela.

<a id="variables"></a>
## Variáveis

Escreva uma variável como `{{nome}}`; cada geração a troca pelo valor do projeto. A lista sob o editor mostra as variáveis que este tipo de modelo pode usar e o que cada uma traz, como `{{channel_name}}`, `{{persona}}` ou `{{narration_sentences}}`. `{{video_title}}` é o título do YouTube quando já foi escrito, senão o do projeto. `{{target_length}}` e `{{frame_shape}}` seguem o [formato](projects.md#format) do vídeo: o tamanho do roteiro (ou a [duração](projects.md#length) do projeto, quando ele escolhe uma) e o formato das imagens. Um modelo de roteiro sem `{{target_length}}` ignora os dois. `{{script_shape}}` (modelos de roteiro) diz como se constrói um roteiro desse formato, como [Roteiro](script.md#shape) descreve; um projeto com duração própria recebe a do Short. `{{first_line}}` (modelos de roteiro) traz a primeira frase da [ideia](themes-ranking.md#suggest) do vídeo; um modelo que não a coloca abre com ela mesmo assim, porque o Bardo a acrescenta no fim. `{{past_openings}}` (modelos de roteiro) traz as primeiras palavras dos roteiros dos últimos vídeos do canal, para o novo abrir de outro jeito: os vídeos com que o [aviso de variedade](uploading.md#variety) compara, ou "none yet". Um modelo de roteiro cujo prompt você editou não recebe nenhuma das duas até você colocá-las. `{{scene_pace}}` (modelos de prompts de imagem) diz a cada quanto tempo a imagem muda: mais rápido nos dez primeiros segundos de um Short, como [Cenas](scenes.md#plan) descreve, e num projeto com duração própria; um modelo cujas instruções você editou mantém o ritmo que elas pedem até você colocá-la. `{{timed_script}}` (modelos de prompt de música) traz o que o vídeo diz: a narração com o momento em que cada frase é falada, ou só o roteiro enquanto não houver narração. `{{script}}` (modelos de miniatura e de metadados) traz o roteiro como está salvo. Um modelo de prompt de música ou de miniatura cujo prompt você editou mantém esse prompt, sem o roteiro, até você colocar a variável. `{{visual_style}}` (modelos de prompts de imagem e de miniatura) é o [estilo visual](channels.md#style) do vídeo: que um foi escolhido e as palavras que o Bardo acrescenta a cada imagem por ele, ou que nenhum foi escolhido. O Bardo acrescenta o estilo escolhido às imagens, diga o modelo o que disser. Um modelo cuja parte de prompt você editou e que não tem a variável nunca conta ao Claude que um estilo foi escolhido, então o Claude continua escrevendo o visual das notas em cada prompt: inclua nele uma linha com `{{visual_style}}`. `{{fixed_cast}}` (modelos de prompts de imagem) traz os personagens escolhidos em [Quem aparece](scenes.md#who-appears), cada um com a aparência, as notas, os pertences e a instrução deste vídeo; `{{fixed_places}}` e `{{fixed_objects}}` trazem do mesmo jeito os lugares e objetos escolhidos. Um modelo que não coloca uma delas a recebe depois do prompt. `{{style_script}}` e `{{style_narration}}` (modelos de roteiro), `{{style_pacing}}` (modelos de prompts de imagem) e `{{style_music}}` (modelos de prompt de música) trazem as seções ligadas do [estilo aprendido](styles.md#in-use) do vídeo. Os modelos padrão do Bardo não as colocam: uma seção ligada entra depois do prompt sob o título dela, e um modelo que coloca a variável decide onde ela entra, uma vez só. `{{dossier}}` (modelos de roteiro e de prompts de imagem) tem as entradas confirmadas do [dossiê](dossier.md#prompts) do vídeo, agrupadas em fatos, mitos e lendas, e ficção, cada grupo sob uma linha que diz como usá-lo; nos modelos de prompts de imagem ela começa com uma regra para mostrar pessoas reais pelo papel, pela época e pelo cenário quando o dossiê tem alguma. Um modelo que não a posiciona a recebe depois do prompt, sob um título, quando o vídeo tem entradas confirmadas. Uma variável escrita errado ou desconhecida, ou sem o `}}` de fechamento, impede que o modelo seja salvo.

<a id="save"></a>
## Salvar e recomeçar

**Salvar como nova versão** guarda o seu texto como a próxima versão; quando nada mudou, nenhuma versão é criada. **Descartar alterações** volta à versão atual. **Carregar o padrão do Bardo** põe no editor o texto com que o Bardo veio, para salvar como nova versão se você quiser de volta.

<a id="sharing"></a>
## Compartilhar com outros projetos

Quando um projeto tem o próprio modelo, **Compartilhamento**, abaixo do editor, marca o modelo como **Compartilhável** para seus outros projetos, exporta para um deles, torna o modelo global ou o salva em arquivo. **Importar de outro projeto**, no menu **⋯** ao lado do nome do modelo, traz o modelo de outro projeto: um vinculado recebe cada nova versão do original e não pode ser salvo aqui; um independente copia só a versão mais recente, como a próxima versão do modelo deste projeto. Veja [Compartilhar entre projetos](global-library.md#sharing).
