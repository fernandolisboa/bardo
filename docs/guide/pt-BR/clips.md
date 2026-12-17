---
id: clips
title: Clipes
group: production
place: videos/clips
tour: clips
---

# Clipes

Um clipe anima a imagem de uma cena num vídeo curto. Os clipes são opcionais: uma cena sem clipe mostra a imagem parada no vídeo. Eles ficam na etapa [Clipes](bardo:go/videos/clips), que se abre quando uma cena tem imagem ([Cenas e imagens](scenes.md)). [Mostre a etapa para mim](bardo:tour/clips).

<a id="animate"></a>
## Animar as cenas

**Animar cenas sem clipe** envia ao provedor de vídeo, numa só tarefa, cada cena que tem imagem e não tem clipe; **Animar** numa cena faz só aquela. O [modo de produção](projects.md#mode) do vídeo diz quais cenas o primeiro botão envia: no **Gancho animado** ele vira **Animar o gancho** e envia só as cenas que começam nos primeiros 10 segundos, e no **Econômico** ele não aparece, já que todas as cenas ficam em imagens com movimento. **Animar** numa cena funciona em qualquer modo. Uma cena de anúncio que o Bardo compôs a partir de uma imagem do produto ([As cenas de um anúncio](scenes.md#ad)) nunca é animada, em nenhum modo: o corte mostra essa imagem como ela é. Cada clipe dura o tempo em que a cena é narrada, dentro das durações que o modelo aceita; num modelo de durações fixas, uma cena um pouco mais longa que uma delas leva esse clipe mais curto, [em câmera lenta](#stretch). Uma cena que falha não para as outras. Quando o pedido de uma cena falha do lado do provedor, o Bardo nunca a envia de novo por conta própria: nem quando a tarefa espera uma falha passageira passar e recomeça, nem quando o Bardo é fechado e aberto de novo. Só quando você mesmo tenta a tarefa de novo é que elas são enviadas, junto com as cenas que a tarefa ainda não tinha enviado. Uma cena cujo clipe a tarefa já entregou fica como está, mesmo que você tenha rejeitado ou substituído esse clipe depois, e uma cena que você animou à parte depois que a tarefa começou não é enviada de novo. Uma tarefa não pode ser tentada de novo enquanto outra anima uma de suas cenas: espere essa terminar. Enquanto as cenas estão desatualizadas depois de uma nova narração, nada é animado até elas serem ajustadas a ela ou planejadas de novo ([Cenas](scenes.md#fit)).

Os clipes são feitos pela Higgsfield, pelo Kling ou pelo Google, com a sua própria chave de cada um ([Suas chaves de API](api-keys.md#providers)), ou com os créditos do seu plano Higgsfield depois que você faz login nele ([O plano Higgsfield](api-keys.md#higgsfield-plan)). Cancelar uma rodada para a espera, não o provedor: um clipe já enviado ainda pode ficar pronto e ser cobrado. Um clipe entra em [Custos](costs.md), e conta para o [teto](projects.md#mode) do vídeo, a partir do momento em que o provedor o aceita, mesmo que o Bardo nunca o baixe. Um clipe que o provedor informa que falhou ou que recusou não é cobrado e não deixa custo; um clipe de que o provedor já não sabe dar notícia (um pedido que ele esqueceu, por exemplo) mantém o custo, porque pode ter sido cobrado. Se um clipe pronto não puder ser baixado (o link expirou, por exemplo), tentar a tarefa de novo busca o mesmo clipe em vez de pagar por outro; **Animar** na cena pede um clipe novo, e paga por ele. O Google não tem como dizer ao Bardo se um pedido cuja resposta nunca chegou (a conexão caiu, ou o Bardo foi fechado no meio do pedido) iniciou um clipe. O Bardo não envia esse pedido de novo sozinho: a cena falha dizendo que o clipe pode ter sido feito, o preço dele entra em Custos porque o Google pode ter cobrado, e tentar a tarefa de novo pede um clipe novo. Confira o seu uso no Google quando o valor importar.

<a id="motion"></a>
## Movimento

O **prompt de movimento** diz como a imagem se move: um movimento de câmera e no máximo uma ação simples do assunto. O Claude escreve um para cada cena quando [planeja as cenas](scenes.md#plan); cenas planejadas antes disso usam o prompt de imagem, marcadas como **Igual ao prompt de imagem**. **Editar movimento** o muda para o próximo clipe da cena, e salvá-lo vazio volta ao do Claude.

Embaixo dele, **Câmera** diz como a cena é filmada, em quatro linhas: **Posição** (onde a câmera fica), **Lente**, **Movimento** e **O que o espectador entende** (o que o plano conta). O Claude as preenche quando planeja as cenas; cenas planejadas antes mostram **Não definido**. **Editar** em uma linha a muda, em poucas palavras em inglês, e salvá-la vazia deixa por conta da imagem. O prompt do clipe as leva depois do movimento, então uma mudança vale a partir do próximo clipe da cena.

<a id="references"></a>
## O que o clipe vê

As imagens com que a imagem da cena foi desenhada (os retratos do elenco, a foto do produto, o lugar e os objetos recorrentes) também vão ao modelo de vídeo com o clipe da cena, nos modelos cujos provedores documentam imagens de referência: hoje o Seedance 2.0, o Seedance 2.0 Mini, o Seedance 2.5 e o Happy Wan no plano da Higgsfield. Cada uma vai com uma função no prompt do clipe (quem é a pessoa, como é o lugar, a aparência exata do produto), seguida de regras de continuidade, do que não acrescentar e de manter tudo igual de um quadro a outro. As pessoas vão primeiro, depois o produto, o lugar e os objetos; passado o limite do modelo (ou doze referências), o resto fica de fora. Todo outro modelo recebe a imagem e o prompt da cena como antes, com a linha da câmera da cena (veja Movimento) e sem referências.

O Happy Wan só aceita referências sem um primeiro quadro: com referências, a imagem da cena vai como a primeira delas, e o clipe abre o mais perto dela que o modelo consegue, não exatamente nela. Um clipe que precisa começar ou terminar num quadro exato (um que [começa da cena anterior](#follow-on)) mantém seus quadros e vai sem referências no Happy Wan.

**Referências**, ao lado da duração e do modelo do clipe, lista as referências enviadas com suas funções e as que ficaram de fora com o motivo. Entregá-las não custa nada; o clipe custa o que qualquer clipe do seu modelo custa. Uma imagem desenhada antes de o Bardo guardar essa lista envia os retratos com que foi desenhada que o elenco ainda tem.

<a id="motion-guide"></a>
## Guia de movimento

Um **guia de movimento** ([mostrar](bardo:show/videos/clips#clip-motion-guide)) é uma animação curta e cinza de formas simples (caixas, bolas, tubos, o chão e o céu) que mostra ao modelo de vídeo a câmera, a lente, o enquadramento e o tempo do clipe como uma imagem a seguir, não uma frase que ele pode ignorar. Ele é oferecido numa cena desenhada cujo modelo de vídeo recebe vídeos de referência: hoje o Seedance 2.0, o Seedance 2.0 Mini, o Seedance 2.5 e o Happy Wan no plano da Higgsfield, para uma cena tão longa quanto o modelo aceita (de 2 a 15 segundos no Seedance 2.0 e no Mini).

**Criar guia de movimento** faz o modelo de texto escrever o guia a partir da cena: o que é dito, o que a imagem mostra, como ela se move e a câmera dela (veja Movimento), com a duração da narração. Uma resposta que não é um guia válido é pedida mais uma vez com o que estava errado. Depois o Bardo o desenha neste computador, de graça, com o renderizador escolhido em [Guias de movimento](motion-guide-settings.md): um quadro de cada plano (a **folha de contato**) e o próprio guia, no formato do vídeo. O modelo de texto olha a folha de contato uma vez e pode corrigir o guia; uma correção é desenhada de novo no lugar da primeira. Escrever e conferir custam o que dois pedidos de texto custam, mostrado ao lado do botão; desenhar não custa nada. Com **Perguntar toda vez** nas Configurações, a cena pergunta qual renderizador o desenha. O motor C++ desenha só 1920 × 1080: num vídeo vertical a cena diz isso e oferece o port em Rust para aquele guia, sem nunca trocar sozinha.

A cena então mostra a folha de contato, o que a desenhou e o que a conferência disse. **Tocar guia** o abre no seu player de vídeo. **Aprovar guia** deixa que ele vá com os clipes da cena; até lá, os clipes vão sem ele. Mudar a câmera da cena pede a aprovação de novo, e **Criar o guia de novo** o substitui. **Remover guia** o apaga com os arquivos dele.

Um guia aprovado vai como o primeiro vídeo de referência do clipe, com uma função no prompt: a câmera, a lente, o enquadramento e o tempo, nunca a aparência cinza. As notas do clipe registram a impressão digital do guia e o renderizador que o desenhou, ou por que ele não foi (não aprovado, um modelo que não recebe vídeos de referência, uma cena mais longa do que o modelo aceita, um clipe que precisa começar num quadro exato no Happy Wan). Entregá-lo não custa nada; o clipe custa o que qualquer clipe do seu modelo custa.

<a id="model"></a>
## Modelo de vídeo

Cada cena usa o modelo padrão do vídeo, a menos que você escolha outro para ela em **Modelo de vídeo**: o do [modo de produção](projects.md#mode) (Kling 2.6 ou 3.0) ou, no **Tudo animado, modelo do canal**, o do canal, definido em [Canais](bardo:go/channels). Escolha em passos, como em Canais: **Provedor**, **Modelo**, **Versão** e **Variante** ([Escolher um modelo](channels.md#model-picker)); a primeira opção de **Provedor** volta ao padrão do vídeo. Os modelos mudam no visual, nas durações que aceitam e no preço. Quando um provedor descontinua um modelo, como o Google fez com o Veo 3.1, os canais e as cenas salvos com ele passam a usar o modelo que o provedor oferece no lugar, aqui o Gemini Omni Flash na mesma resolução; a etapa ou a cena diz o nome dos dois modelos, e o preço embaixo da cena é o do modelo novo. Se o modelo de uma cena deixou de ser oferecido e nada ficou no lugar, a cena avisa; escolha outro.

<a id="review"></a>
## Revisar um clipe

Um novo clipe espera ao lado do atual como **Novo clipe para revisar**. **Reproduza-o** primeiro (**Reproduzir**), depois **Usar o novo clipe** ou **Descartar**. O clipe de uma cena mostra a duração e o modelo; **Usar a imagem parada** tira o clipe e volta à imagem. Quando a imagem da cena muda depois que o clipe foi feito, o clipe fica marcado como **Imagem mudou**.

<a id="drafts"></a>
## Rascunhos e finais

Quando **Clipes das cenas** do canal está em **Primeiro um rascunho em 480p** ([Canais](channels.md#clip-drafts)) e o modelo de vídeo da cena tem nível de rascunho, o clipe da cena é feito como um rascunho barato em 480p: o botão diz **Animar como rascunho**, e a linha abaixo do modelo mostra o preço do rascunho, depois quanto a versão final acrescenta, depois o preço do clipe completo. O número de *clipes* da etapa diz o preço dos rascunhos e quanto as finais vão acrescentar, e o passo na [Visão geral](overview.md) também; a estimativa do vídeo inteiro em [Projetos](projects.md#mode) conta os dois. Hoje os modelos com rascunho são o Seedance 2.0 e o Seedance 2.5 no plano da Higgsfield; os outros modelos fazem os clipes como antes.

Revise o rascunho como qualquer clipe novo e use-o: ele toca no corte, marcado como **Rascunho**. Depois, **Fazer o final**, com o preço no botão, paga pelo final, que mantém o rascunho aprovado e nunca gera o clipe de novo:

- O **Seedance 2.5** finaliza o próprio rascunho em 1080p a partir do pedido do rascunho: o mesmo movimento, mais nítido. Ele faz isso em até sete dias depois do rascunho; um rascunho mais antigo mostra **Antigo demais para o modelo finalizar**.
- O **Seedance 2.0** não finaliza rascunhos, então o rascunho passa por upscale para 1080p no Topaz: os mesmos quadros. A Higgsfield não informa o preço de um upscale antes de rodar, então o preço é uma estimativa até um upscale real ser medido.

O final aguarda revisão ao lado do rascunho, como qualquer clipe novo. **Em resolução final** pula o rascunho e faz um clipe novo na resolução do próprio modelo, pelo preço cheio: é uma nova geração, então o movimento e a atuação mudam. Custos mostra rascunhos e finais separados. Clipes feitos antes de você ligar os rascunhos ficam como estão.

<a id="follow-on"></a>
## Começar da cena anterior

**Começar da cena anterior** ([mostrar](bardo:show/videos/clips#clip-follow-on)), sob o modelo de uma cena desenhada, faz o próximo clipe dela começar do último quadro que o espectador vê da cena anterior, em vez da imagem da própria cena, para que os dois planos se emendem sem corte na imagem. Esse quadro é o último que o corte mostra da cena anterior: o último quadro do clipe dela (um novo clipe esperando revisão conta, então uma rodada pode encadear cenas), a imagem parada dela, ou o último quadro da filmagem encontrada como a cena a toca. Uma imagem que o Bardo compôs, como a foto do produto de um anúncio, nunca vai para um modelo, então uma cena depois dela não oferece a opção. O Bardo lê esse quadro no seu computador e o entrega ao modelo de vídeo com o prompt de movimento, que então diz para onde o plano vai. Fica desligado até você ligar. O Bardo marca **Continua a cena anterior** numa cena que o planejador disse continuar a anterior, no mesmo lugar e com pelo menos uma pessoa do elenco em comum; a marca nunca liga a opção.

Com um modelo que termina num quadro dado, **e terminar na imagem desta cena** também entrega a imagem da cena como último quadro do clipe, para que ele chegue aonde a cena foi desenhada. Com outros modelos essa opção não aparece, e o clipe só começa da cena anterior.

Um clipe que começa da cena anterior é feito depois do clipe de onde parte: numa rodada de várias cenas, a cadeia é feita em ordem, e uma cena cujo clipe anterior está sendo feito por um job iniciado antes espera esse job. Se o clipe anterior não foi feito, na mesma rodada ou nesse job anterior, a cena falha sem ser enviada. Ele é enviado uma vez e custa o mesmo que qualquer clipe do modelo. O clipe leva a etiqueta **Continuação**. Quando a cena anterior muda e não termina mais nesse quadro (um novo clipe, a imagem parada, a filmagem cortada de outro jeito), o clipe fica marcado como **A cena anterior mudou** e o corte mostra a imagem parada da cena até você animá-la de novo; uma continuação depois dela muda junto. Quando uma rodada fez os dois clipes, use primeiro o novo clipe da cena anterior: uma continuação usada antes dele mostra **Use primeiro o novo clipe da cena anterior** e volta ao corte quando você o usar. O quadro vem das cenas como foram planejadas, então aparar a cena anterior no editor não o muda.

Depois de uma cena encontrada, a opção só é oferecida quando aquela filmagem ou imagem pode ir para um modelo de vídeo: a licença permite alterações, não é uma importação declarada que não seja sua, e a [revisão de mídia](dossier.md#media-review) a leu e não apontou pessoa identificável nem menor. Caso contrário, a cena diz por quê. Um clipe feito de um quadro de mídia encontrada é um clipe derivado: toda publicação que o mostra credita essa mídia como adaptada, e ele conta como [material de terceiros](editor.md#reuse).

<a id="chat"></a>
## Ajustar um clipe com IA

**Ajustar com IA**, embaixo do clipe de uma cena, abre o [chat da cena](scenes.md#chat) no clipe; os botões **Imagem** e **Clipe** do chat trocam o assunto do próximo pedido. Escreva o que deve mudar no clipe: *câmera mais lenta*, *ela vira para a janela*, *deixe a xícara branca*. O Claude olha a imagem da cena e três quadros do clipe (o primeiro, o do meio e o último, tirados no seu computador, sem custo) e responde com o que entendeu e até três opções, cada uma com seu preço:

- **Editar este clipe** envia o próprio clipe ao Gemini Omni com a instrução do Claude em inglês, e o Gemini Omni muda só o que foi pedido: o movimento, o ritmo e a imagem da cena ficam. Serve para mudanças de aparência (uma cor, um objeto, a luz), e o Claude a recomenda para elas, a menos que a imagem seja a referência de outras cenas (veja a última opção). Aparece quando você tem uma chave do Gemini, o clipe tem de 3 a 15 segundos e o formato é 16:9 ou 9:16. Uma cena do [produto em uso](#product-check) não a oferece, nem um [rascunho](#drafts): editar um rascunho daria um clipe em baixa resolução sem final, então use **Fazer o final** primeiro e edite o final. O preço é o dos segundos do clipe na tarifa do Gemini Omni, na resolução da cena quando ela usa o Gemini Omni e em 720p nos outros casos, registrado em Custos com o job que a fez. O Google não edita vídeos enviados no Espaço Econômico Europeu, na Suíça nem no Reino Unido; lá a edição falha como não permitida, **Detalhes** embaixo dela traz o motivo dado pelo Google, e o caminho é **Novo clipe**.
- **Novo clipe** faz um novo clipe da mesma imagem, movido pelo prompt de movimento reescrito com a sua mudança, com o modelo de vídeo da cena. Serve para mudanças de movimento e de câmera, e o Claude o recomenda para elas. O preço é o do [próximo clipe](#cost) da cena.
- **Editar a imagem, depois um novo clipe** primeiro edita a imagem da cena, como **Editar esta imagem** faz em Cenas. A nova imagem espera sua revisão: **Usar a nova imagem** começa sozinho o novo clipe a partir dela, e **Manter a atual** encerra a opção sem animar nada. O preço, mostrado de antemão, é o da edição mais o do clipe. O Claude a recomenda quando a mudança deve valer também na imagem parada, como quando a imagem é a que outras cenas do mesmo lugar usam de referência ([O mesmo lugar](scenes.md#same-place)). Se, quando você usar a nova imagem, o clipe custar mais do que o preço mostrado ou atingir um orçamento, ele não começa: a cena fica com o prompt de movimento reescrito, então animá-la de novo faz o clipe pedido. Uma cena do [produto em uso](#product-check) não oferece esta opção: edite a imagem no chat da imagem, confira o produto e depois peça um novo clipe.

Você pode aplicar qualquer opção oferecida, seja qual for a recomendada. Enviar paga só a resposta do Claude; nada é feito até você aplicar uma opção, e passando de um orçamento o Bardo pergunta antes, uma vez para a edição e o clipe juntos. O novo clipe espera ao lado do atual como todo [novo clipe](#review): **Usar o novo clipe** também faz do prompt de movimento reescrito o da cena (a menos que você o tenha mudado desde então), e **Descartar** deixa a cena como estava. Enquanto uma imagem ou um clipe novo espera revisão, nenhuma opção se aplica. Uma opção proposta para um clipe ou uma imagem que a cena não tem mais não se aplica: envie o pedido de novo. Se o arquivo do clipe sumiu, o Claude vê só a imagem. Uma edição só se aplica ao clipe para o qual foi proposta: se a cena passar a usar outro clipe antes de a edição ser enviada, nada é enviado. O Bardo entrega o clipe ao Google junto com o pedido, ou o envia antes quando é grande, e manda a edição uma vez só: se a resposta do Google se perder no caminho, a edição pode ter sido feita e cobrada, então ela conta em Custos e não é enviada de novo a menos que você tente de novo.

<a id="product-check"></a>
## O produto em uso

Uma cena do [produto em uso](scenes.md#product-check) só é animada depois que você conferiu o produto na imagem dela; até lá ela mostra **Conferir produto** e **Animar cenas sem clipe** a deixa de fora. O prompt de movimento dela começa com uma frase fixa: o produto fica rígido e sem mudanças, e só a câmera ou a pessoa se mexe. O clipe dela espera uma conferência própria: **Reproduza** e observe o produto, depois **Continua igual**. Até você conferir, o corte mostra a imagem conferida no lugar do clipe. Um clipe novo usado na cena precisa ser conferido de novo.

<a id="stretch"></a>
## Clipes em câmera lenta

Um modelo de durações fixas (o Kling 2.6 faz 5 ou 10 segundos) raramente tem a duração da cena. Em vez de pagar pelo clipe mais longo e cortar o resto, o Bardo pede o mais curto e o reproduz mais devagar, para terminar junto com a cena: por padrão, uma cena de 6,5 segundos paga 5 segundos, não 10. Nesse caso, sob **Próximo clipe** aparece **Toca em câmera lenta para caber na cena**, e o clipe ganha a marca **Em câmera lenta**; o inspetor do editor mostra a duração com que ele foi feito e a duração em que toca.

O Bardo mescla os quadros intermediários em vez de repeti-los, então um clipe em câmera lenta não engasga. Por padrão um clipe estica em até 40%, o que o reproduz a cerca de 70% da velocidade ou mais rápido; uma cena longa demais para isso leva a duração seguinte e toca na velocidade normal, e uma cena mais longa que todas as durações leva a maior, em câmera lenta até onde o limite deixa. **Reproduzir** numa cena abre o arquivo do clipe como ele foi feito; a prévia do editor e o render o mostram em câmera lenta. O canal define o limite, ou desliga a câmera lenta, em [Duração dos clipes](channels.md#clip-length). Um clipe guarda o limite com que foi feito: mudar o canal muda os próximos clipes, nunca os que você já tem. Modelos que aceitam qualquer duração dentro de uma faixa fazem cada clipe com a duração da cena e nunca ficam em câmera lenta.

<a id="cost"></a>
## Quanto custa um clipe

Sob o modelo, **Próximo clipe** ([mostrar](bardo:show/videos/clips#clip-cost)) diz quanto vai durar o próximo clipe da cena, se ele vai tocar em câmera lenta e quanto ele custa pela tarifa do provedor; a estimativa sob **Animar cenas sem clipe** soma a rodada. O provedor cobra cada segundo. Um modelo sem tarifa em [Custos](bardo:go/costs) avisa, e você pode cadastrar o preço dele lá.
