# Registro de alterações

O que mudou em cada versão do Bardo, da mais nova para a mais antiga. Cada
versão é uma [release no GitHub](https://github.com/fernandolisboa/bardo/releases)
com o instalador, e as notas dela trazem a seção abaixo e a do
[`CHANGELOG.md`](CHANGELOG.md), em inglês. Este registro começa na 0.7.0;
as versões anteriores estão só no `CHANGELOG.md`.

## Unreleased

### Clipes

- **Cancelar uma tarefa de clipes cancela os clipes no provedor**
  (#291): os clipes que a API da Higgsfield ou o BytePlus ModelArk ainda
  não começaram são cancelados lá e saem de Custos, porque não são
  cobrados. Um clipe que já está sendo feito, ou enviado a um provedor
  que não cancela (Kling, Google, o plano Higgsfield), mantém o custo, e
  **Tentar de novo** retoma esse clipe sem pagar outra vez. Antes de
  cancelar, Tarefas diz quantos clipes foram enviados e o que ainda será
  cobrado. As pontes funcionam do mesmo jeito, e **Parar de esperar**
  numa tomada também.
- **Um clipe já pago é buscado, não comprado de novo** (#297): quando uma
  tarefa cancelada, ou que não conseguiu baixar o clipe, deixou um clipe
  pago para trás e a cena ainda pede esse mesmo clipe, Animar avisa e
  oferece buscá-lo sem custo novo. Um clipe novo, com o preço no botão,
  continua a um clique. Com a imagem, o prompt de movimento, o modelo, a
  duração ou as referências mudados, Animar faz um clipe novo como antes.
- **Tentar de novo busca um clipe que outra tarefa parada já pagou**
  (#751): tentar de novo uma tarefa de clipes mais antiga enviava a cena
  outra vez mesmo quando uma tarefa cancelada depois tinha exatamente
  esse clipe, já pago. Agora busca esse clipe, sem segundo pedido nem
  segundo custo, e a pergunta do orçamento conta só o que falta pagar.
  Uma cena mudada desde então é enviada como antes.
- **Uma continuação já paga não é comprada de novo quando a cena
  anterior fica sem clipe novo** (#763): uma continuação que esperava
  outra tarefa era enviada, e paga, quando essa tarefa era cancelada ou
  falhava, mesmo que uma tarefa parada tivesse exatamente esse clipe.
  Agora ela não é enviada, a cena diz por quê, e Tentar de novo
  busca o clipe pago.
- **Um clipe pode continuar o clipe anterior** (#494): com o
  Gemini Omni, **Começar da cena anterior** tem uma segunda opção, **e
  continuar o clipe dela**. O clipe parte dos últimos segundos
  do clipe anterior em vez do último quadro, o movimento também
  continua, e só os segundos novos são guardados. O Google não diz se
  cobra também o trecho que recebe, então a cena mostra o preço como
  **até**, os orçamentos contam com ele e Custos guarda o que o Google
  informa. Vem desligado; o Google recusa no Espaço Econômico Europeu,
  na Suíça e no Reino Unido. A política de privacidade diz o que é
  enviado, então o Bardo pede que você a aceite de novo.
- **Um rótulo longo da câmera não espreme mais o valor** (#773): nas
  linhas da câmera de uma cena, um valor que fica sem espaço ao lado do
  rótulo agora ocupa uma linha própria embaixo dele, em vez de quebrar de
  poucas em poucas letras.
- **Cada referência deixada de fora de um clipe guarda o motivo** (#1036):
  **Referências** perdia o motivo de um clipe que começa ou termina num
  quadro exato, e os nomes que vinham depois.
- **Um objeto recorrente vai com o clipe como objeto** (#1049): a imagem
  de um objeto recorrente era enviada ao modelo do clipe como a
  referência de uma pessoa, e assim aparecia em **Referências**. Agora
  vai como o que é, também nas cenas já desenhadas.
- **Um clipe à espera da sua revisão diz quando é rascunho** (#1036,
  #1049): só o clipe em uso tinha a marca **Rascunho**. A linha com os preços de um
  rascunho não passa mais da borda do painel, nem a pergunta da conferência
  do produto num clipe, que deixava o ⓘ fora de alcance.
- **Três textos que diziam outra coisa** (#1049): de uma mixagem abaixo do
  alvo de uma rede se dizia que estava acima, e agora a revisão diz quanto
  o render a muda. Um botão não diz mais "até menos de US$ 0,01". Um
  cartão final ainda sem imagem não diz mais que a imagem mostra um
  desenho antigo, e uma imagem desatualizada não está mais "ainda não
  composta".
- **Uma chave que falta diz de que modelo é** (#1049): sem a chave da
  OpenAI, **Gerar imagens** num modelo da OpenAI dizia que ela era do modelo
  que escreve cenas; agora diz que é do modelo de imagem.

### Cortes

- **Vídeos de origem e seus créditos** (#705): um lugar novo, Cortes,
  guarda os vídeos longos de onde você vai tirar cortes, no projeto
  aberto e em Sem projeto. Escolha um arquivo de vídeo ou solte-o na
  tela: o Bardo o reconhece em instantes e não copia nada, e o encontra
  de novo com Localizar… quando ele muda de lugar. Cole o link do
  original, e o autor e o título vêm do YouTube, TikTok, X ou Vimeo; as
  marcações do próprio arquivo preenchem o que o link não traz, e o que
  você digita nunca é substituído. Um pacote de projeto leva os vídeos
  de origem com os créditos e sem os arquivos. A política de
  privacidade diz o que um link colado envia.
- **Ler um vídeo de origem** (#706): um vídeo de origem tem a aba
  Transcrição. Ler o vídeo escreve o que é dito e quem diz, anota risadas
  e aplausos e encontra onde a câmera corta. Você vê quanto som é
  enviado, para quem e quanto custa antes de qualquer coisa sair do
  computador, e a imagem nunca sai. Um vídeo longo vai em partes,
  guardadas assim que são respondidas: parar, uma resposta perdida ou ler
  mais depois só paga o que falta, e o mesmo arquivo nunca é pago duas
  vezes. Busque na transcrição inteira, clique em qualquer palavra para
  reproduzir a partir dela, dê nome às pessoas e junte duas que são a
  mesma. A leitura usa o provedor escolhido em Transcrição; o Google diz
  quem fala e não diz os sons. A política de privacidade diz o que é
  enviado.
- **Encontrar os cortes** (#707): depois que um vídeo de origem é lido, a
  aba nova Cortes sugere os melhores momentos dele. Diga quantos, de que
  duração e o que procurar, e veja antes o que é enviado e quanto custa.
  Todo corte começa e termina entre palavras que foram ditas, dentro da
  duração pedida, e tem título, frase de abertura e por que foi
  escolhido. O motor de decisão dá uma nota de 0 a 100 a cada um, e sem a
  chave dele eles vêm sem nota. Reproduza cada um, mova o início e o fim
  por uma palavra ou uma frase, e mantenha ou descarte. Buscar de novo
  não mexe no que você manteve, mudou ou descartou. Você também pode
  marcar um corte à mão, de graça e sem chave, sobre as palavras ou com o
  player. Créditos ainda vazios recebem o programa ou as pessoas ouvidas.
  Modelos de prompt tem um tipo novo para a busca, e a política de privacidade diz
  o que é enviado.
- **A montagem de um corte** (#708): a base para fazer os vídeos, ainda
  sem nada na tela. O Bardo já consegue copiar um corte de um vídeo longo
  sem codificar de novo, com 20 segundos de sobra de cada lado, e montá-lo
  no editor com a imagem e a voz presas uma à outra: dividir, aparar,
  remover ou reordenar um pedaço move as duas, e desfazer traz as duas de
  volta. As legendas, a palavra que está sendo dita, o encaixe nas
  palavras e a música que abaixa sob a voz seguem o que é dito nele. Todo
  o resto abre, edita e renderiza como antes.
- **O vídeo de um corte** (#709): todo corte que você manteve tem Criar
  vídeo. Ele vira um vídeo vertical do canal do vídeo de origem, ou um
  avulso, com legendas e a voz original, e passa por quatro etapas:
  Corte, Edição, Render e Publicação. Não custa nada quando as palavras
  já foram lidas; quando não foram, você vê antes quanto custa ouvi-las,
  ou cria sem legendas. O vídeo guarda a própria cópia, então continua
  funcionando quando o vídeo de origem ou o arquivo dele some. Ele dá
  crédito a quem o vídeo de origem dá, no texto do post e sobre a imagem
  nos primeiros 5 segundos, e em um cartão no fim se você quiser; cada
  lugar pode ser desligado, e um vídeo pode ter um crédito só dele.
  Corrigir o crédito do vídeo de origem chega aos vídeos dele e marca o
  que levava o antigo. Os posts são escritos a partir do que é dito nele.
  Modelos de prompt tem um tipo novo para eles, e a política de privacidade diz o
  que é enviado.
- **Um quadro colocado à mão fica depois que o Bardo acha quem fala**
  (#1039): colocado no editor antes de o Bardo olhar o vídeo, ele se
  perdia quando a busca terminava. Agora ele fica no primeiro plano do
  corte.
- **O quadro segue quem fala** (#710): em um vídeo vertical feito de um
  corte, cada plano é enquadrado na pessoa que está falando, e o quadro
  desliza atrás de quem se mexe. Tudo é feito no seu computador, sem
  custo, enquanto o trecho é cortado. No editor, selecione o clipe para
  ver a imagem inteira com os rostos: clique em outro rosto, arraste o
  quadro ou volte para o centro, plano a plano, e desfaça como qualquer
  edição. Sem um rosto para seguir, o quadro fica no meio. Qualquer clipe
  em 9:16 também pode mostrar a imagem inteira sobre um desfoque dela
  mesma, no lugar das faixas. Em vídeos feitos antes disso, clique em
  Procurar quem fala na etapa Corte.
- **Crie de uma vez todos os cortes que você manteve** (#711): Criar N
  cortes… pergunta uma vez até onde ir (pronto para editar, renderizado ou
  renderizado com posts escritos), o formato, o quadro, o crédito e as
  legendas, e mostra quanto todos custam e quanto ocupam no disco. Depois
  cada um segue sozinho: um que não pode continuar diz por quê e não
  atrapalha os outros, e fechar o Bardo no meio não perde nada nem paga
  duas vezes. Os vídeos ficam lado a lado no vídeo de origem, para tocar um
  depois do outro, marcados como Não assistido até você assistir. Nada é
  enviado. O Bardo lembra as opções de cada canal, e você pode salvar outras
  com um nome; o arquivo de configurações leva as duas.
- **Agende os posts de todos os cortes com uma revisão só** (#712): Agendar…
  distribui os vídeos prontos de um vídeo de origem pelos próximos dias, com
  as contas, quantos por dia, os horários, o primeiro dia e a ordem que você
  escolher, e você muda ou tira qualquer um. Uma revisão mostra então cada
  post, o que fica de fora e por quê, o que cada rede ainda aceita e o que o
  X cobra, e uma confirmação envia ou agenda todos. O YouTube publica no
  horário sozinho, o Bardo ou o agente em segundo plano publica no Instagram
  e no X, e o TikTok recebe rascunhos conforme há espaço na caixa de
  entrada.
- **Texto e ritmo de um corte** (#713): o formulário que cria todos e uma
  nova aba Texto e ritmo no editor colocam uma frase de abertura nos
  primeiros 3 segundos ou o tempo todo, uma barra de progresso, a marca do
  canal no canto e um cartão final com o nome do canal e onde está o vídeo
  completo. Cobrem as palavras da sua lista, com um bipe no som e
  asteriscos nas legendas e nos posts. Encurtam pausas longas, tiram
  vícios de fala de uma lista por idioma que você pode editar, e abrem com
  a frase mais forte. Cada opção é uma chave que você pode desligar
  depois, e o resto do corte fica. O arquivo do TikTok vai sem a marca e
  sem o cartão final, que o TikTok não aceita de apps. As listas de
  palavras vão no arquivo de configurações.
- **Voz e trilha de um corte** (#714): o formulário que cria todos e um
  novo cartão Som, na etapa do próprio corte, limpam a voz de ruído,
  música e eco, ou a dizem na voz de um narrador, para todos ou para uma
  das pessoas ouvidas. O preço aparece antes, e nenhum corte nem legenda
  sai do lugar. Cada voz feita fica guardada, e voltar a qualquer uma, ou
  à que foi gravada, é grátis. Uma voz trocada marca o aviso de conteúdo
  sintético na revisão do envio, onde você pode desmarcar. Uma trilha, importada ou composta uma vez a partir de uma linha sua, vai por
  baixo de quantos cortes você quiser e abaixa enquanto alguém fala. A
  política de privacidade (versão 29) diz o que vai para a ElevenLabs ou o
  Google para isso.
- **Abertura e fechamento narrados em um corte** (#715): um narrador seu
  diz uma ou duas frases antes do corte, depois dele, ou nos dois: um
  contexto, uma pergunta ou a opinião do canal. O Bardo manda escrever a
  partir do que é dito no corte, ou você digita, e você lê antes de ganhar
  voz, a não ser que marque para seguir direto. Ele avisa quando um texto
  cita algo que o corte não diz. A imagem por trás fica parada, desfocada
  ou rodando sem som, o som da origem fica mudo por baixo, e as legendas
  mostram o texto. Os dois preços aparecem antes. Um narrador com voz
  realista marca o aviso de conteúdo sintético na revisão do envio. O guia
  diz o que YouTube, Instagram e TikTok pedem de vídeos reaproveitados, e
  por que esta é a opção que responde a isso. A política de privacidade
  (versão 30) diz o que é enviado.
- **Cortes no que aparece, e a partir de um link do YouTube** (#716): além
  do que é dito, o Bardo pode procurar cortes na imagem, como um gol, uma
  queda ou uma reação. O Gemini, do Google, vê uma cópia pequena do vídeo,
  que é removida depois, e os momentos dele entram com nota junto das
  outras sugestões. Nada precisa ser lido antes, então um vídeo em que
  ninguém fala, ou sem som, agora também funciona. Cole o link de um vídeo
  público do YouTube e as sugestões vêm antes de você ter o arquivo: o
  Bardo não baixa nada, e criar um vídeo pede o arquivo e reproduz um
  momento nele, para você acertar a diferença entre os tempos dele e os do
  link. A política de privacidade (versão 34) diz o que é enviado.
- **Mais quadros para um corte** (#717): um corte vertical pode mostrar
  duas janelas do vídeo de origem, duas pessoas uma em cima da outra, ou a
  câmera de uma live ou aula em cima da tela. Com *Duas janelas onde
  couber*, o Bardo as usa nos planos que pedem, a partir das pessoas e da
  câmera que encontra no seu computador. No editor, cada plano aceita uma
  janela, duas pessoas, ou tela e câmera, e você arrasta as duas janelas
  sobre a imagem, divide o quadro em outro ponto ou troca as duas de
  lugar. As legendas ficam entre as duas. *Mais perto nas frases fortes*
  traz a imagem um passo mais perto enquanto as frases que sustentam o
  corte são ditas. As duas opções começam desligadas, e os cortes que você
  já criou continuam iguais.
- **Cortes em outro idioma** (#718): mostre as legendas de um corte
  traduzidas para inglês, português, espanhol, francês ou alemão, no lugar
  do que é dito ou embaixo. Cada frase mantém o seu tempo e fica com a sua
  fala quando você edita o corte, e dá para corrigir qualquer linha.
  *Dublar* vai além: todos falam o outro idioma com uma voz parecida com a
  sua, feita pela ElevenLabs, e o corte continua com a mesma duração. O
  preço é por minuto e alto, então aparece à parte do resto antes de você
  confirmar; a voz como foi gravada fica a um clique, de graça, e o aviso
  de conteúdo sintético começa marcado. Os posts, o crédito e uma abertura
  narrada escritos depois seguem o idioma. A chave da ElevenLabs precisa da
  permissão Dubbing. A política de privacidade (versão 40) diz o que é
  enviado.
- **O primeiro lote de cortes de um canal começa com a frase de abertura
  e pausas mais curtas** (#864): Criar N cortes… abre com a frase de
  abertura na tela nos 3 primeiros segundos e as pausas longas
  encurtadas, as duas de graça, em vez de tudo desligado. Desligue ali
  ou depois, no editor. Um canal que já criou um lote continua com as
  últimas opções que usou. As pausas ficam como estão quando um corte
  foi encontrado no que aparece, porque o momento pode estar nelas.
  Criar vídeo em um corte só faz o mesmo até o canal criar o primeiro
  lote.
- **Publicar um corte longo não pede mais narração nem cenas** (#909): um
  corte não tem essas etapas. O cartão Capítulos agora diz como digitar
  os tempos na descrição por conta própria, e o Fundo da miniatura
  oferece o que um corte pode ter, um fundo desenhado.
- **Os momentos sugeridos vêm primeiro, e Enter passa por eles** (#879):
  enquanto um vídeo de origem tem momentos para decidir, eles ficam antes
  dos vídeos criados de outros. **Manter** ou **Descartar** pelo teclado
  passa para o mesmo botão do próximo e, depois do último, para **Criar N
  cortes**.
- **Um vídeo gravado num plano só pode ser assistido em busca de cortes**
  (#540): achar cortes pelo que se vê falhava com um erro de mídia num
  trecho cuja imagem nunca muda de plano, como uma pessoa falando para uma
  câmera parada, e aprender um estilo de um vídeo assim também falhava.
- **O vídeo de origem para quando você sai dele** (#1036): ele seguia
  tocando, com som, depois que você abria outro lugar.
- **Onde estão os posts de um lote acompanha o que acontece** (#1054): com
  os vídeos feitos na tela, um post cancelado em Tarefas continuava ali
  como agendado, e um a caminho nunca dizia que chegou, até você sair do
  lugar e voltar. Agora cada um muda na hora, e a linha que conta todos
  também.
- **Quando um rascunho na fila sai é igual em todo lugar** (#1054): um
  rascunho do TikTok além dos cinco do dia dizia em Tarefas que esperava
  por uma hora a partir de agora, que é só quando o Bardo procura vaga de
  novo. Agora diz qual limite ele espera e quando abre uma vaga, como em
  Publicar.
- **Horários que passam pela mudança do relógio** (#1054): a revisão de
  vários posts mostrava a distância de hoje até o UTC em dias depois da
  mudança do relógio. Agora ela diz só o fuso.
- **Um horário errado não é prometido** (#1054): com uma data que não dá
  para ler, o formulário de adiantar ainda dizia que o post sairia na
  última data certa. Essa conta agora sai de **O que vai ser postado**
  até a data ficar certa.
- **Um Reel ou post a caminho sobrevive à suspensão do computador**
  (#1054): quando o computador suspendia enquanto o Instagram ou o X ainda
  processava o vídeo, o Bardo voltava, desistia do post e o deixava sem
  publicar. Agora ele continua e publica, ainda uma vez só. Se volta mais
  de 15 minutos depois do horário agendado, deixa o post para você decidir,
  como já diz que faz.
- **O primeiro trecho de um corte pode ser puxado pelo começo** (#1056):
  arrastá-lo para antes de 0:00 não fazia nada, e os segundos de sobra que
  um corte guarda antes do seu começo ficavam fora de alcance. O que você
  arrasta agora volta, com a imagem, a voz e as legendas, até onde o
  arquivo vai.
- **Voltar para duas janelas traz de volta o plano inteiro** (#1056): com
  *Duas janelas onde couber* ligado, *Uma janela* mudava por inteiro um
  plano em que duas pessoas se revezam, mas *Duas pessoas* depois mudava
  só a fala sob o cursor. Agora cada uma muda o plano inteiro.
- **O aviso sobre uma gravação posta num corte diz o que aconteceu**
  (#1056): dizia que a narração e as legendas tinham ficado onde estavam,
  quando os clipes de um corte levam as deles e só a música fica.

### Legendas

- **As legendas de um vídeo vertical saem de baixo do texto das redes**
  (#783): em 9:16, os estilos Limpa e Tarja ficavam bem embaixo, onde
  TikTok, Reels e Shorts escrevem a conta e a descrição. Agora ficam a
  um quarto da altura, como Impacto já ficava, e as longas se afastam
  dos botões da direita. O editor também mostra as legendas ali. Vídeos
  em 16:9, 4:5 e 1:1 continuam iguais. Os arquivos que você já
  renderizou não ficam desatualizados: renderize de novo para mudar as
  legendas de lugar.

### Roteiro

- **Escreva você o roteiro** (#983): ao lado de **Gerar roteiro**,
  **Escrever o meu** abre a página vazia para digitar ou colar um texto seu.
  Não precisa de chave e não custa nada. O primeiro **Salvar** cria o
  roteiro, e a partir daí ele é como qualquer outro: quanto dura, as
  checagens quando você pedir, a narração, adiantar o vídeo. Um roteiro
  gerado depois espera ao lado do seu até você aceitá-lo. Um anúncio
  continua precisando do briefing confirmado antes.
- **O roteiro é uma página para ler** (#903): em tamanho de leitura, uma
  frase da narração por linha, com as checagens ao lado. O que uma nota
  aponta fica marcado no texto; clique na nota para ir à frase, ou na
  frase para ver a nota. Uma nota cujas palavras você mudou diz isso.
  Quanto o roteiro dura fica embaixo do texto. As quebras de linha só
  aparecem na tela: abrir um roteiro nunca o altera. **Música** e **Outros
  idiomas** agora são abas da etapa, e uma aba diz quando algo nela espera
  por você. Numa janela estreita, o texto vem primeiro e as checagens ficam
  embaixo dele.
- **As edições do roteiro que você não salvou não se perdem mais** (#951):
  abrir outro vídeo, ou fechar o Bardo, descartava tudo sem avisar. Agora
  elas ficam com o vídeo, marcadas como **Não salvo**, até você salvar ou
  descartar, e o mesmo vale para a nota do que deve mudar e para as suas
  edições no prompt de música. Se o roteiro for trocado nesse meio-tempo, a
  página avisa e mostra os dois. Escrever o prompt de música de novo e
  **Gerar música** esperam você salvar ou descartar as edições dele.
- **Ctrl+Z traz de volta as edições do roteiro que você descartou** (#955):
  **Descartar alterações** as apagava de vez. O teclado fica no texto logo
  depois, então desfazer funciona na hora, até você abrir outro vídeo.
- **A pergunta de custo não sobra mais depois que o roteiro muda** (#955):
  com uma nota em **O que deve mudar**, editar o roteiro deixava o botão
  de continuar na tela, e ele não fazia nada. Agora a pergunta fecha quando
  você edita, e a linha embaixo da nota pede para salvar antes. Numa janela
  estreita ela também aparece na tela quando abre, em vez de ficar escondida
  acima do roteiro.
- **A pergunta ao passar do teto de um vídeo tem contas que batem** (#978):
  ela dizia quanto o passo custa e um resto que incluía o passo em alguns
  casos e em outros não. Agora diz quanto o passo soma e o que falta do
  vídeo fora ele, do mesmo jeito para todo passo. Em Cenas e Clipes ela
  também diz qual é o passo e a cena, então outra cena na tela não engana.
- **Um passo que não custa nada não pergunta mais por causa do teto**
  (#978), como as cenas planejadas no seu plano Claude. Ele também não para o
  **Adiantar** nem segura uma conferência por IA. Um passo de preço
  desconhecido continua perguntando.
- **A página acompanha o cursor** (#955): com uma nova versão esperando
  acima do roteiro, o que você digitava no fim ficava abaixo da borda da
  janela.
- **Um Short e um vídeo longo são escritos de jeitos diferentes** (#852):
  o roteiro de um Short abre já dentro da história, tem uma ideia só, uma
  virada, e para na frase que fecha. O de um vídeo longo faz uma promessa,
  abre cada pergunta antes de fechar a anterior, traz algo novo a cada um
  ou dois minutos e entrega o que o título prometeu. Antes, os dois recebiam
  o mesmo pedido com outro tamanho. Um projeto com duração própria é escrito
  como um Short; os anúncios mantêm o modelo deles.
- **Os roteiros são pedidos em palavras fáceis de dizer** (#852), sem as
  frases feitas e as figuras que soam artificiais: o que a revisão do
  roteiro procura agora é pedido antes a quem escreve.
- **Um roteiro novo não abre como os últimos** (#852): quem escreve recebe
  as primeiras palavras dos últimos vídeos do canal, os mesmos com que o
  aviso de variedade compara. A política de privacidade diz isso, então o
  Bardo pede que você a aceite de novo antes de usar o YouTube.
- Um modelo de roteiro que você nunca mudou passa para o novo padrão. Um
  que você editou fica como está, e pode usar `{{script_shape}}` e
  `{{past_openings}}` (#852).
- **A duração do roteiro aparece antes de a narração ser paga** (#853): ao
  lado da contagem de palavras, cerca de quanto ele dura e o que o vídeo
  busca, enquanto você digita. Um roteiro um quarto ou mais fora disso ganha
  um aviso em Roteiro e acima do preço da narração, dizendo por quanto.
- **A Narração avisa quando nenhuma checagem leu o que o roteiro afirma**
  (#853): um vídeo sem entrada confirmada no dossiê não tem com o que ser
  conferido. Anúncios e vídeos marcados só como ficção ficam de fora.
  Nenhum dos dois avisos trava nada, e quem adianta um vídeo vê os dois na
  lista do que não foi visto.
- **Diga o que deve mudar antes de escrever um roteiro de novo** (#854): ao
  lado de **Gerar de novo**, um campo aceita até 500 caracteres. Quem
  escreve recebe o roteiro como está salvo e a sua nota, e o novo espera a
  revisão com a nota à vista. Um anúncio continua dizendo só o que as
  afirmações do briefing dizem, e o campo vale também para uma versão em
  outro idioma. A nota fica se a escrita parar, e o campo em branco pede um
  roteiro inteiramente novo, como antes. A política de privacidade diz o que
  é enviado, então o Bardo pede que você a aceite de novo antes de usar o
  YouTube.
- **O prompt de música e a miniatura são escritos a partir do roteiro**
  (#855): os dois saíam só do título e do ângulo. O prompt de música agora
  diz onde a música sobe, se contém e se acalma, nos tempos da narração
  quando ela já existe. A miniatura parte da imagem ou do fato concreto
  mais forte do roteiro, sem entregar o final. O preço de cada um conta o
  roteiro, cerca de um centavo de dólar a mais num vídeo longo. Em cada
  modelo, a parte que você nunca editou (instruções ou prompt) se atualiza
  sozinha, e a que você editou fica; um prompt seu recebe o roteiro quando
  você coloca nele `{{timed_script}}` (música) ou `{{script}}`
  (miniatura). A política de privacidade diz o que é enviado, então o
  Bardo pede que você a aceite de novo antes de usar o YouTube.
- **Os botões do prompt de música só ligam quando fazem algo** (#1019):
  **Salvar** e **Descartar alterações** ficam desligados até o prompt mudar.
- **Uma frase não termina mais depois de "Dr."** (#1050): o ponto de um
  título, de uma inicial ou de uma abreviação (*Dr. Voss*, *J. Hall*,
  *5 p.m. on Monday*, *Sra. Lima*, *p. ex.*) era tomado pelo fim de uma
  frase. Por isso uma cena, uma legenda ou uma tomada podia começar entre
  *Dr.* e o nome, e as checagens e os prompts contavam uma frase a mais.
  Agora todos dividem frases por uma regra só, em inglês e em
  português, e uma frase que termina mesmo numa abreviação continua
  terminando ali. Cenas, legendas e tomadas já feitas ficam como estão, e
  as notas das checagens já feitas continuam nas suas frases.

### Narração

- **A narração mostra a sua onda** (#904): ao lado do botão de tocar, com
  o que já tocou preenchido, para ver as pausas e quanto falta. Um clique
  ou um arraste nela vai até ali; com o teclado, Espaço toca e as setas
  andam 5 segundos. As palavras acompanham, e a que está sendo falada
  aparece. As notas abertas da revisão da narração são marcas sobre a
  onda: escolher uma toca a partir dela e mostra a nota.
- **Só uma coisa toca por vez** (#904): começar uma amostra de voz, uma
  faixa, uma prévia ou a narração pausa o que tocava antes.
- **Uma voz que o Eleven v4 recusa é dita** (#1078): a narração falhava com
  "uma resposta que o Bardo não entende". Agora diz que o modelo não aceita
  esta voz, e para escolher outra voz ou outro modelo.

### Cenas

- **Um filmador para cenas escritas em HTML** (#740): a base das cenas
  livres, ainda sem nada na tela. O Bardo já consegue ler uma página
  escrita por um modelo de texto, recusar o que não conhece e filmá-la com
  o Edge, Chrome, Brave ou Helium que já está no computador: sem janela,
  sem rede, sem nenhum dado da sua navegação e sem deixar nada para trás
  quando termina.
- **Os estados de uma cena não aparecem mais cortados na tabela** (#535):
  um mais longo, como *Palavras mudaram* ou *Livre falhou*, continua numa
  segunda linha, assim como a contagem de notas graves abaixo dele, e a
  revisão do render diz que os valores sem apoio no dossiê também podem
  estar em cenas livres.
- **O valor de *Planejar de novo* não é mais cortado em janela estreita**
  (#535): com as cenas desatualizadas e imagens faltando, *Gerar imagens*,
  ao lado, se recolhe ao ícone e ao valor.
- **Uma versão só diz *Confira as deixas* onde a deixa foi para outra
  palavra** (#535): uma versão no mesmo idioma marcava todas as cenas
  compostas, também as ditas com as mesmas palavras.
- **Uma imagem recusada não faz mais as próximas parecerem quase de
  graça** (#535): o provedor cobra de uma imagem que recusa só o texto, e
  o Bardo tomava isso como o preço de costume, como em *Gerar 5 imagens ·
  menos de US$ 0,01*. O preço agora segue só as imagens desenhadas.
- **A pergunta sobre uma etapa paga aparece com os botões** (#535): feita
  a partir de um aviso aberto de Cenas ou Clipes, como por *Desenhar
  todas de novo* acima do teto do vídeo, ela não cabia embaixo dos
  avisos, e *Continuar mesmo assim* e *Cancelar* ficavam atrás da
  tabela. Agora os avisos se recolhem e, em janela pequena, os detalhes
  que ficam sobre a lista saem da frente e as linhas cedem à pergunta a
  altura de que ela precisa.

### Canais

- **O grafismo do canal é você quem define** (#504): **Grafismo**, no
  formulário do canal, guarda as cores, as fontes, os cantos e a
  espessura das linhas com que as cenas compostas são desenhadas, com uma
  cena de exemplo que muda junto e um aviso onde uma cor fica difícil de
  ler. Três novos tipos de fonte se juntam a Cartaz: Limpa, Editorial e
  Técnica. Salvar compõe de novo, de graça, as cenas dos vídeos que
  seguem o canal, depois de dizer quantas são.
- **Um vídeo publicado mantém o grafismo dele** (#504): exportado, enviado
  ou ligado à publicação, o vídeo mantém o grafismo com que saiu, mude o
  canal o que mudar depois. **Voltar a seguir o canal**, nas
  configurações do vídeo, o descarta. Um vídeo avulso tem ali o seu
  próprio grafismo.
- **Um estilo aprendido sugere grafismo** (#504): as cores e o tipo de
  letra vistos no texto na tela dos vídeos de referência entram nos
  ajustes sugeridos, para um canal ou um vídeo avulso.
- **Um aviso quando os vídeos de um canal ficam parecidos demais**
  (#476): a Visão geral e as revisões do envio e da exportação dizem
  quando um vídeo repete a maior parte do que os últimos do canal fazem:
  modelo do roteiro, tamanho, número de cenas, visual, primeiras palavras
  do roteiro e do título, miniatura, mistura de tipos de cena e música.
  Cada nome leva aonde isso muda. O Bardo compara o que já guarda, sem IA
  e sem custo, e não bloqueia nada; o limite e quantos vídeos entram na
  comparação ficam em **Configurações › Dossiê**.
- **Uma checagem do ritmo do corte** (#475): o editor e a revisão do
  render listam onde a imagem fica igual por tempo demais, com o início e
  a duração de cada trecho; um clique leva o cursor de reprodução até
  lá. Clipes tocando, movimento nas imagens fixas, transições e os
  elementos de uma cena composta contam como mudança. O limite é de 5
  segundos em um Short e 10 em um vídeo longo, os dois em
  **Configurações › Dossiê**, ou a mediana dos planos do estilo aprendido
  em uso. Roda neste computador, não custa nada e não bloqueia nada.
- **Movimento nas imagens com profundidade** (#480): o que está perto numa
  imagem pode se mover um pouco mais do que o que está longe, em qualquer
  zoom ou pan. Uma chave no editor para cada imagem, e **Profundidade** ao
  lado da intensidade no canal. Ligada nos canais novos e desligada nos
  que você já tem, para os cortes deles ficarem como estão. Estilos de
  linha fina ou área chapada (pixel art, flat, desenho animado 2D, lousa,
  lápis, nanquim, mangá, quadrinhos) ficam sem, a menos que você ligue. A
  profundidade é lida neste computador, uma vez por imagem, sem custo;
  essas imagens levam cerca de 2 a 3 vezes mais para renderizar.
- **O motivo de um canal não mudar de projeto se lê como lista** (#880):
  em **Mover para outro projeto…** o aviso quebrava uma letra por linha
  ao lado dos motivos. Agora os motivos ficam embaixo dele.

### Editor

- **A janela de corte acompanha a mão até a borda da imagem** (#1095):
  arrastada para fora da prévia em 9:16 num gesto rápido, ela parava antes
  da borda. O mesmo valia para as duas janelas de um corte.
- **O recado para uma ponte de IA fica guardado** (#1013): o que você
  digitava para o modelo se perdia ao abrir a ponte de outro corte ou fechar
  o editor. Agora ele espera no corte dele, também depois de outro vídeo,
  outro projeto e de reiniciar, e está no campo quando você abre aquela
  ponte. Se o corte deixou de existir, o editor mostra o recado, para copiar
  ou descartar. Um clique no campo agora mantém o teclado nele: antes, as
  letras digitadas em seguida acionavam os atalhos do editor e podiam
  dividir um clipe.
- **Mapa da gravação** (#477): uma gravação longa lida como texto. **Abrir
  o mapa**, embaixo de um arquivo de vídeo que você importou ou declarou,
  lista os momentos dele, cada um com o tempo, uma imagem e o que é dito.
  Busque por palavras, marque um trecho por momentos, por palavras ou por
  dois pontos no player, e **Pôr no corte** o coloca na faixa de vídeo já
  aparado, em uma edição que dá para desfazer. Ler as falas é pago, com o
  preço antes; achar só os cortes de câmera é grátis e não envia nada. O
  que foi lido fica guardado com o arquivo e vai no pacote do vídeo. A
  gravação de onde saiu a narração pode ser trazida para a mídia, com o
  próprio mapa. A política de privacidade diz o que é enviado, então o
  Bardo pede que você a aceite de novo.
- **Trechos citados** (#479): a filmagem de uma obra de outra pessoa que a
  sua narração comenta pode ser declarada como **Comentário ou crítica**,
  com a obra de que ela é. Ela entra no corte em trechos que você escolhe
  no mapa dela, sobre a voz ou em uma pausa feita para ela, e cada um diz
  quais frases o comentam e para que serve. O editor e as revisões mostram
  quanto eles ocupam e quanto você comenta, e avisam quando um está sem
  frase, sem finalidade ou passa de um limite. Os limites são do próprio
  Bardo, você os muda em Configurações › Dossiê, e nada é bloqueado. Uma
  narração nova guarda os seus trechos, prontos para voltar. Cada
  exportação grava um registro deles, `excerpts.txt`, e **Salvar o
  registro…**, em Créditos, o grava para um envio.
- **Trechos citados tocam o próprio som** (#752): um trecho em uma pausa
  agora é ouvido, e um sobre a voz também quando você liga **Tocar o som
  dele**. Cada um tem um volume, e o cabeçalho da faixa de vídeo tem um
  volume e um mudo para todos. A música abaixa para eles, o loudness do
  render os conta, e o registro diz quais são ouvidos. Trechos que já
  estavam em um corte continuam em silêncio até você ligar o som deles.
- **A linha do tempo inteira à vista** (#877): as faixas de legendas,
  vídeo, narração, música e efeitos dividem a altura da linha do tempo,
  então nenhuma fica cortada em uma janela pequena. Arraste a borda de
  cima para faixas mais altas; um clique duplo desfaz. As ferramentas
  ficam em uma linha só, com as últimas em **⋯** quando a janela é
  estreita, e o zoom mantém o cursor de reprodução no lugar. Uma cena
  ainda sem imagem diz **A compor** ou **Sem clipe**. Sem nada
  selecionado, o painel trata do corte inteiro: a duração, o acabamento e
  o estilo das legendas. A aba **Estilos de legenda**, que nunca abria,
  saiu. Uma gravação posta antes de outros clipes avisa que só a faixa de
  vídeo andou.
- **O tour do editor fica com o teclado** (#877): depois do primeiro
  passo, ← → e Enter mexiam no cursor de reprodução em vez do tour.

- **O editor funciona só com o teclado** (#1016): o **Tab** passava por
  cima de todos os botões do editor. Agora ele chega à barra de cima, ao
  painel de cenas e mídia, ao player, às ferramentas e faixas da linha do
  tempo e ao inspetor inteiro, uma parada por grupo de botões, com as
  setas dentro dele; Enter ou Espaço aciona, um ícone diz o nome dele
  junto do anel, e Esc devolve as teclas às faixas. **Ctrl+←** e
  **Ctrl+→** selecionam o item anterior ou o seguinte, **↑** e **↓**
  trocam de faixa, e a borda de cima da linha do tempo e o mapa da
  gravação também atendem às setas. A próxima sugestão de corte agora é
  **N**, não Tab. As listas de vídeos, os projetos no seletor, os cortes
  encontrados, as cores e os fundos para escolher e o **Nesta página** do
  guia são alcançados do mesmo jeito.
- **O editor diz quando um clipe é mídia encontrada** (#535): o cartão
  mostrava um prompt que não é usado, e os detalhes diziam que a cena não
  tinha imagem.
- **A prévia de um clipe mais longo que o filme dele começa onde deve**
  (#536): um clipe esticado além do fim do filme podia também começar depois
  desse fim, e não mostrava nada.
- **O anel do teclado nunca se perde no editor** (#536): quando o botão
  apertado some, como ao remover um clipe, o teclado volta para as trilhas.
- **Vídeos longos abrem e trocam de etapa em um instante** (#536): as
  legendas de um vídeo de 40 minutos eram comparadas, uma a uma, com a
  narração inteira: Cenas, Edição e Render levavam até dez vezes mais.
- **As sugestões de corte perguntam do orçamento em palavras que dá para
  ler** (#536): nos temas claros a pergunta saía clara sobre o painel escuro
  do editor, e a linha do mês passava da borda.
- **A checagem de ritmo acende o trecho escolhido** (#536): a linha dele na
  lista ficava como estava.
- **Um arquivo recusado na importação diz por quê onde você olha** (#536): o
  motivo ficava abaixo do que aparece do painel de mídia.
- **O mesmo modelo por dois caminhos se distingue na ponte** (#536): quando
  um modelo de vídeo é oferecido pelo fabricante e pelo plano da Higgsfield,
  cada um diz de quem é.
- **A ajuda funciona sobre o editor** (#536): com o Guia aberto ali, o menu
  dele e o cartão de atalhos abrem, e o Ctrl+F1 também.

### Anúncios

- **Recorte um produto da foto** (#300): **Recortar**, embaixo de uma foto
  nas imagens do produto e no inspetor de uma foto do produto, tira o
  fundo da foto, e o produto fica em pé sobre o fundo do anúncio. Roda no
  seu computador, de graça e sem chave. Você vê o recorte ao lado do
  cartão e escolhe; o Bardo sugere o cartão quando algo no recorte parece
  errado. Toda cor é da própria foto, e seu arquivo nunca é alterado. O
  primeiro recorte baixa o modelo, de uns 90 MB, uma única vez. Funciona
  para um produto sozinho e inteiro na foto, numa superfície lisa ou
  contra uma parede.

### Produtos

- **A pergunta ao excluir um produto diz tudo que vai junto** (#1037): ela
  citava só as imagens e o logo; a imagem de conceito, a ficha, os públicos
  e os ângulos de anúncio também vão.
- **Uma exclusão recusada para de avisar quando o desenho acaba** (#1037):
  *Uma imagem de conceito já está sendo desenhada para este produto* ficava
  ali com nada mais sendo desenhado.
- **Uma foto vai para o provedor sem o que a câmera anotou nela**
  (#538): a foto de um produto de até 3,5 MB, e uma foto pequena usada
  como referência, iam como chegaram, com o local em que foram tiradas
  quando o celular o anotou. Agora são regravadas antes, e a que não pode
  ser regravada não é enviada; o seu arquivo fica como está. A cópia de um
  vídeo de referência enviada para análise também perde o local.
- **O que a pesquisa precisa é dito por inteiro** (#538): com um plano em
  primeiro lugar e sem chave, a ficha do produto diz que a pesquisa na
  web precisa da chave do provedor dela, e que o resto pode ser escrito
  no plano.

### Estilos aprendidos

- **Uma cópia vinculada não oferece mais Recusar de novo** (#1037): em
  **Nomes mantidos de fora**, o botão de uma cópia que só segue o original não fazia
  nada além de dizer isso.
- **Um endereço ou nome recusado some quando você digita de novo**
  (#1037): o que havia de errado no anterior ficava sob o campo, mesmo
  com o campo vazio.
- **Um texto que espera fica aberto enquanto você tira um nome dele**
  (#1037): ele fechava na primeira letra digitada sobre o nome, e o resto
  do que se digitava se perdia.

### Mundo

- **Um clique duplo em "Manter a nova" mantém a pose uma vez só** (#1037):
  o segundo clique pedia de novo, e a página dizia que a imagem não existia
  mais, embora ela tivesse sido mantida.

### Backup

- **A restauração não espera mais por uma tarefa parada** (#294): depois
  de o Bardo fechar no meio de uma tarefa, a restauração podia ser
  recusada por até 30 segundos por causa dela, embora nada mais a
  executasse. Agora ela começa na hora. O backup automático semanal também
  não segura mais uma restauração.

### Projetos

- **Esc fecha a lista de projetos depois de importar** (#1039, #1048): quando uma
  importação começava pela lista, o teclado ficava sem lugar e o Esc não
  fazia nada. Agora a busca da lista recebe o teclado.
- **O post de outra rede abre do começo em Publicação** (#1049): ele abria
  na altura em que o anterior tinha ficado, com **Revisar envio** fora da
  vista.
- **O texto que você não salvou fica guardado em todas as etapas** (#953):
  os prompts de uma cena, o prompt de uma tomada, o briefing, o cartão
  final e os textos para o gerenciador de um anúncio, o post de cada rede,
  o texto e o prompt da miniatura e o nome de um capítulo se perdiam quando
  você abria outro vídeo ou fechava o Bardo. Agora ficam com o vídeo,
  marcados como **Não salvo**, até você salvar ou descartar, e a etapa diz
  isso na faixa. Se o texto salvo for escrito de novo nesse meio-tempo, o
  Bardo mostra os dois. O texto cuja cena, tomada ou capítulo não existe
  mais não vai para outro: um aviso o guarda, para copiar ou descartar.
  Confirmar um envio espera enquanto o post na tela não está salvo, e
  desenhar ou animar uma cena cujo prompt tem edições também espera. No
  alto contraste, um campo que não aceita digitação ficou mais fácil de
  ler, e numa janela estreita as abas da etapa Roteiro não são mais
  cortadas.
- **O formulário de uma cena composta guarda o que você não salvou**
  (#957): o que você digitava e escolhia nele se perdia quando você via
  outra cena ou outro vídeo, ou fechava o Bardo. Agora ele está lá quando
  você volta, marcado como **Não salvo**, mesmo que ainda não esteja
  certo. Escolha outro tipo para a cena e o formulário espera por
  **Composta**; planeje as cenas de novo e um aviso guarda os textos dele,
  para copiar ou descartar. E mais: na Publicação, a linha de uma rede com
  edições diz **Não salvo**, e *Escrever todos de novo* as conta;
  **Adiantar** diz de quais etapas não vai ler as edições; uma linha da
  câmera em edição mantém o nome; e uma edição em Clipes não segura mais
  as edições de imagem do chat, nem uma em Cenas as de clipe.
- **Continuar diz quais palavras segue** (#978): quando você mudava o que uma
  cena livre deve mostrar depois que a escrita dela parou, **Continuar**
  escrevia as palavras de antes sem avisar. Agora avisa, e **Escrever cenas
  livres** recomeça essa cena a partir das novas.
- **Uma cena livre guarda o que você não salvou** (#958): **O que deve
  mostrar** e uma mudança que você estava pedindo se perdiam quando você
  via outra cena ou outro vídeo, ou fechava o Bardo. Agora cada um está no
  campo quando você volta, marcado como **Não salvo**. Uma mudança fica
  com a versão para a qual foi digitada e, se essa versão some, um aviso
  guarda o texto, para copiar ou descartar; planejar as cenas de novo faz
  o mesmo. Escolha outro tipo por cima de uma cena livre nova e o texto
  espera por **Livre**. **Escrever cenas livres**, **Continuar** e
  **Escrever a mudança** esperam enquanto o que a cena deve mostrar tem
  edições.
- **O Bardo pode dar sozinho os próximos passos de um vídeo** (#506):
  **Adiantar…**, no cabeçalho do vídeo, passa pelo dossiê e pelo roteiro
  enquanto você faz outra coisa. Você escolhe a última etapa, se ele
  pesquisa o assunto e escreve a bíblia da história antes, e se
  afirmações sinalizadas o fazem parar; o formulário mostra quanto
  custaria, onde ele pararia e o que pode dar errado, e só começa depois
  que você aceita. Ele para onde teria de perguntar a você: no teto do
  vídeo, em um orçamento, em um modelo sem preço, em uma tarefa que
  falhou ou foi cancelada, em um passo que substituiria trabalho seu.
  Nunca reenvia uma resposta perdida e segue depois que o Bardo é
  fechado e aberto. Tudo o que ele escreveu ou confirmou fica marcado
  como **Não visto** e em uma lista até você olhar.
- **Adiantar agora vai até os clipes** (#507): depois do roteiro, o Bardo
  pode narrar, planejar as cenas, desenhá-las, animá-las e pôr nas cenas
  os clipes que fez. Ele nunca põe nada no lugar de uma imagem ou de um
  clipe em uso, não mexe no que já esperava por você e não salva nada no
  seu Mundo. Quando algumas cenas não puderam ser feitas, ele para, e
  **Continuar** faz só essas. Com um modelo que faz rascunhos primeiro,
  escolha se ele para nos rascunhos ou segue até as versões finais. A
  lista do que não foi visto mostra miniaturas e tira uma etapa inteira
  de uma vez.
- **Adiantar agora vai até o render** (#508): depois dos clipes, o Bardo
  confere o corte e renderiza um arquivo para cada conta do canal, ou
  para cada rede quando o vídeo não tem nenhuma. Uma rede que uma
  verificação bloqueia fica sem arquivo, e o Bardo diz qual e por quê; ele
  para quando todas estão bloqueadas ou quando o corte mostra clipes cujo
  arquivo sumiu. Um render que parou só segue quando você aperta
  **Continuar**. Os arquivos ficam na lista como **Não visto** com os
  avisos das verificações deles, e a lista avisa quando você nunca abriu
  o corte no editor. Um corte feito dos Destaques também pode ser
  adiantado até o render dele.
- **Adiantar agora vai até a Publicação, sem postar** (#509): o Bardo
  escreve os textos dos posts quando o vídeo não tem nenhum e exporta uma
  pasta para cada rede. Um texto que passa do limite da rede, ou em que os
  créditos não cabem, deixa só essa rede de fora: as outras são
  exportadas, e o Bardo para e diz qual. Ele nunca confirma por você um
  item da revisão de um anúncio, e nunca posta. Cada texto de post fica na
  lista como **Não visto**, e a etapa Publicação e a revisão do envio
  dizem quantas coisas você ainda não olhou, com um caminho para a lista.
  Um corte feito dos Destaques também pode ser adiantado até a Publicação.
- **Adiantar pode postar o vídeo** (#510): com Publicação como última
  etapa, marque as contas do YouTube, do Instagram e do TikTok em que o
  Bardo pode postar e escolha ali a visibilidade, o horário, a capa e o
  resto. Um segundo aviso diz o que sai em cada conta, e nada é postado
  até você aceitar. Depois da exportação todos os envios começam de uma
  vez; uma conta que algo bloqueia fica de fora, com o nome dela na linha,
  e um envio que falhou nunca é refeito sozinho. O TikTok recebe um
  rascunho para terminar no app dele. O X fica com você, porque pede que
  os apps mostrem cada post antes. Os posts ficam na lista como **Não
  visto**, com os links.
- **Aprovar um tema e adiantar** (#511): **Aprovar e adiantar…**, ao lado
  de **Aprovar** em Ideias, começa o vídeo da ideia e o abre com o
  formulário de adiantar. Nada roda até você apertar **Começar**; fechar o
  formulário mantém o vídeo.
- **Adiantar pode usar mídias encontradas** (#512): **Usar mídias
  encontradas**, abaixo da pesquisa no formulário, busca nos acervos de
  mídia depois da pesquisa, faz a revisão de mídia por IA ler o que
  encontrou e aprova até 30 imagens e filmagens para o plano de cenas.
  Só entram as que a revisão leu sem nenhum aviso, com adequação de 70 ou
  mais e uma licença que o Bardo oferece. Cada uma fica como **Não
  visto** na lista até você olhar, e os créditos vão em todo post, como
  sempre. Fica desligado até você marcar.
- **Adiantar faz a música e a miniatura** (#865): um vídeo adiantado
  terminava sem música e sem miniatura. O formulário agora tem **Compor a
  música**, quando o vídeo não tem nenhuma, e **Fazer a miniatura**, para
  um vídeo longo sem miniatura salva. As duas vêm ligadas até você
  desligar, e os dois preços entram na estimativa e contam para o teto. A
  faixa entra sob a voz antes do render, e a miniatura vai com a
  exportação do YouTube. O Bardo nunca substitui as suas, paga cada uma
  uma vez e segue sem a que falhou quando você aperta **Continuar**. As
  duas ficam na lista como **Não visto**. Quando falta uma chave, o
  formulário avisa antes de você começar.
- **Exportar e importar projetos mais rápido** (#702): gravar o pacote de
  um projeto, e trazer um pacote para dentro, não força mais a gravação no
  disco algumas centenas de vezes no caminho, então os dois terminam antes,
  principalmente num disco lento ou de rede. O pacote continua sendo
  conferido inteiro antes de ser gravado.
- **Uma linha de avisos no lugar da pilha** (#899): o que um vídeo tem a
  dizer (uma tarefa que falhou, um orçamento, cenas desatualizadas ou em
  outro estilo, clipes para olhar, o que ficou não visto ao adiantar) é
  uma linha embaixo das etapas, na cor do mais grave, com quantos avisos
  há e os dois primeiros pelo nome. **Ver todos** abre os textos
  completos, com os botões de cada um. As cenas continuam à vista por
  mais avisos que haja. A revisão da IA de uma etapa virou o botão **IA**
  da barra dela, com a contagem de notas abertas, e **Quem aparece**, um
  fato ao lado do título do vídeo que se abre nas configurações dele. Os
  orçamentos do mês saíram de Mundo, Estilos, Narradores, Produtos e
  Ideias: ficam na navegação, em Custos, na linha do vídeo e na pergunta
  antes de uma tarefa que passe deles.
- **O título inteiro do vídeo** (#900): o canal saiu da frente do título
  e agora é o primeiro fato depois dele, então um título de 30 letras
  aparece inteiro na janela padrão em todos os estilos. O menu ao lado do
  título leva aos vídeos de outro canal, e as configurações do vídeo
  dizem o canal dele. O custo do vídeo agora sai do cabeçalho depois do
  modo, da duração e do visual, então uma janela larga sempre o mostra. No Palco a
  barra de ferramentas tem uma linha própria, embaixo dos avisos: as
  etapas mantêm os nomes, e as imagens da galeria enchem a linha ao lado
  do inspetor.
- **O que se faz com um projeto está na linha dele** (#880): o seletor de
  projetos terminava em nove botões do mesmo peso. A pasta, as chaves,
  exportar, arquivar e excluir o projeto aberto estão no menu **⋯** da
  linha dele, e embaixo da lista ficam **Novo projeto…**, **Abrir ou
  importar…** e, quando há algum, **Projetos arquivados**.
- **O texto novo de um estilo aprendido se lê uma vez** (#880): o texto
  que o Bardo propõe para um campo aparecia três vezes. Agora é um texto
  só, no lugar do campo, com o que sai riscado e o que entra sublinhado,
  e **Editar** abre o texto para mudar.
- **Adiantar diz por que não pode começar antes de você apertar** (#880):
  o botão fica desligado, com o motivo na dica e numa linha sob as
  etapas, com **Desarquivar** ou **Localizar…** quando isso resolve.
  Antes ele abria um diálogo com uma frase.
- **A Visão geral diz o próximo passo uma vez** (#880): *Dossiê: 2
  esperando* não aparece mais ao lado do passo que pede para revisá-las.
- **O preço fica com o botão** (#875): todo botão que começa algo pago
  diz quanto custa depois do nome (**Gerar roteiro · cerca de
  US$ 0,21**), em Roteiro, Música, Ideias, Narração, Cenas, Clipes,
  Mundo, Estilos, no dossiê, nas revisões da IA e no editor. O máximo que
  pode custar e quem confere ficam ao lado. **Planejar cenas** tem o
  preço mesmo quando não é o próximo passo, e uma barra estreita não tira
  mais o preço de **Animar**: os nomes das ações menores saem primeiro.
  *Custo estimado* agora só aparece na revisão antes de um passo grande.
- **Uma janela estreita abre na lista** (#876): com menos de 960 px,
  Ideias, Pesquisa, Cenas e Clipes não começam mais com o painel lateral
  por cima de metade da lista. Um botão na barra o abre (**Sugerir
  ideias…**, **Pesquisar…**, **Detalhes da cena**), e escolher uma cena
  também; cada lugar fica como você o deixou enquanto o Bardo está aberto.
  Um passo de tour e um *mostrar* só abrem o painel para o que está nele,
  então o que eles destacam nunca fica atrás dele, e o cartão deles sai de
  cima do que destaca quando a janela é pequena.
- **Todo passo de tour destaca algo** (#927): os passos sobre Ideias e
  Contas, que agora são abas, destacam a entrada da barra lateral que as
  contém.
- **O Ctrl+K acha pelo título uma ideia que espera você** (#1019): Buscar
  ou ir para lista as ideias que você ainda não aprovou nem descartou, e
  escolher uma abre Ideias no cartão dela. Antes, o título não achava nada
  e o Enter abria a ajuda.
- **Uma versão em outro idioma mantém as imagens e o som do original**
  (#1038): eles eram copiados para uma pasta que o vídeo novo não usa, e as
  cenas, os clipes e a música apareciam como perdidos. As versões já feitas
  voltam a mostrá-los.
- **A conferência de uma narração longa não volta mais a 0%** (#1038): o
  progresso recomeçava cada vez que o som da parte seguinte era preparado.
- **A lista de vozes carrega depois que uma chave é salva** (#1038): com a
  lista aberta enquanto uma chave da ElevenLabs ou do Gemini era adicionada
  ou removida, ela esperava para sempre.
- **Uma lista dentro de uma página rola sozinha** (#1038): a roda do mouse
  movia a lista e a página juntas. Agora a página espera o fim da lista.
- **Os canais de um projeto continuam juntos ao trazer as configurações**
  (#1038): com um projeto arquivado de mesmo nome no caminho, cada canal do
  arquivo ganhava um projeto novo só para ele.
- **Um narrador cuja voz sumiu diz isso por inteiro** (#1038): em uma janela
  estreita, o aviso ao lado da voz aparecia cortado.
- **Um limite atingido no provedor diz o que fazer** (#1038): esperar e
  tentar de novo. A mensagem só falava da cota diária do YouTube, qualquer
  que fosse o provedor.
- **A lista de posts que não saíram cabe em uma janela estreita** (#1038):
  o título, ou **Decidir depois**, passava da borda do cartão quando as
  letras são largas.
- **A prévia de uma cena composta acompanha o clipe dela** (#1038): refeito
  por causa de uma pose mantida ou de gráficos mudados em outro lugar, o
  clipe era novo e a prévia ao lado ainda era o desenho antigo.
- **Uma imagem que o Mundo recusa diz o tamanho dela** (#1038): a mensagem
  tinha um buraco no lugar da largura e da altura, que em Produtos aparecem.
- **Um editor estreito diz por inteiro que está fazendo cópias leves**
  (#1038): em uma janela de 640 pixels as linhas sobre a prévia saíam
  cortadas em cima e embaixo.
- **Valores pequenos aparecem como "menos de US$ 0,01"** (#1038), e não mais
  como "até menos de US$ 0,01".
- **Um vídeo fora de um canal segue o *Padrão*, não um canal** (#1053): as
  configurações dele diziam *Padrão do canal* e *Do canal* ao lado do
  narrador, do formato, do estilo e do modo que ele usaria. Agora dizem
  *Padrão*.
- **Compor muitas cenas mostra quanto já foi** (#1053): a tarefa contava cada
  clipe só quando chegava nele, e noventa cenas diziam 92% com oito prontas.
- **A palavra *Versão* sobre um modelo fica inteira** (#1053): em um tema de
  fonte monoespaçada ela se partia em duas sobre uma versão curta.
- **Continuar editando vai até o que o salvamento recusou** (#1053): em um
  modelo de prompt ou em uma conta com o *Salvar* recusado, *Continuar
  editando* devolvia o teclado com o campo fora da vista. Agora o campo
  aparece na tela.
- **Não vistos conta as notas abertas de uma pesquisa** (#1053): depois de
  adiantar um vídeo, a lista contava o que as verificações do roteiro, das
  cenas e do resto deixaram aberto, e nada da verificação das entradas do
  dossiê.
- **Custos diz quando um gasto não foi de um canal** (#1059): um estilo
  aprendido, um produto ou a aparência de um narrador apareciam como canal
  desconhecido. A contagem de notas embaixo de uma cena também aparece
  inteira em uma janela estreita.
- **Visão geral e Vídeos abrem na hora com uma biblioteca grande**
  (#1039): o próximo passo de cada vídeo relia todos os custos do mês para
  dizer quanto gastaria, e centenas de vídeos com milhares de custos
  travavam a janela. Agora o mês é somado uma vez só, e de novo apenas
  depois que algo é salvo.
- **Compartilhar um item avisa que deu certo onde você está olhando**
  (#1039): depois de **Tornar global**, o aviso de que o item está na
  biblioteca global ficava no fim da página, fora de vista. Agora fica logo
  abaixo do nome do item.
- **A pergunta de apagar ou arquivar se libera sozinha** (#1039): feita
  enquanto uma tarefa do projeto rodava, ela continuava bloqueada depois
  que a tarefa acabava, até você fechar e perguntar de novo.
- **Uma pasta de projeto que sumiu não é recriada em silêncio** (#1039):
  com a pasta movida ou o disco desconectado, uma tarefa de um vídeo podia
  criar outra no lugar antigo e salvar ali. Agora ela espera a pasta; uma
  imagem ou uma voz já paga fica guardada e vai para a pasta quando ela
  volta.
- **Importar e Cancelar ficam à vista num pacote com muita coisa**
  (#538): uma lista longa empurrava os dois para fora da janela. Agora a
  lista rola acima deles, e o teclado volta aos projetos quando ela
  fecha.
- **O formulário de uma cópia vinculada não recebe texto** (#1078): os
  campos de um narrador, produto, lugar, personagem, objeto, estilo ou
  modelo que segue o de outro projeto recebiam palavras que nunca poderiam
  ser salvas. Agora são só de leitura, e ainda dá para selecionar e copiar
  o texto. **Desvincular** torna a cópia sua, para mudar.
- **Um item vindo de um arquivo ganha um nome só dele** (#1078): um
  narrador, produto ou estilo aberto de um arquivo ficava com o nome de um
  global que o projeto já listava, e os dois pareciam o mesmo. Agora ganha
  **(importada)** depois do nome.
- **O que uma ação disse some com a próxima** (#1078): "Salvo" ou
  "importado" continuava na tela depois que outra coisa era feita ali, e
  parecia ser sobre ela. Vale para Narradores, Produtos, Mundo, Estilos e
  Modelos de prompt.
- **O Tab fica no seletor de projetos** (#1078): com o seletor aberto,
  Shift+Tab na busca levava o teclado para a página atrás dele. Tab e
  Shift+Tab agora dão a volta dentro dele até ele fechar.

### Tarefas

- **O formulário do Adiantar percebe o que você mudou com ele aberto**
  (#1039): ele leva você às Configurações para ligar um banco de mídia,
  salvar uma chave ou conectar uma conta, e na volta ainda dizia que
  faltava. Agora a opção já pode ser marcada, e o que você tinha escolhido
  continua lá. Se a última etapa que você escolheu ficou pronta nesse
  meio-tempo, ou se o canal ou a visibilidade de uma postagem mudou, ele
  pede que você aceite de novo.
- **Uma tarefa que aguarda a pasta do projeto diz isso mesmo depois de uma
  tentativa que falhou** (#1039): ela dizia que tentaria de novo sozinha, o
  que só acontece quando a pasta volta ou o projeto sai do arquivo.
- **O modelo da OpenAI aparece pelo nome** (#1039): quando a OpenAI
  respondia com o dia da versão, o código do modelo aparecia no lugar.
- **A janela não congela mais enquanto um arquivo grande é gravado**
  (#1082): durante a exportação de um projeto com gigabytes de mídia,
  tudo o que o Bardo salvava, até um clique em **Cancelar**, podia esperar
  meio minuto com a janela parada. Pacotes, backups, pastas movidas,
  exportações e vídeos copiados agora vão para o disco aos poucos, e salvar
  espera só alguns instantes.
- **A barra de progresso de uma tarefa diz de qual tarefa é** (#1039): o
  leitor de tela lia uma porcentagem sem nome.
- **Uma tarefa que falhou de vez não diz mais que está tentando de novo**
  (#798): quando o provedor não respondia e as tentativas automáticas do
  Bardo já tinham acabado, Tarefas, as etapas e as cenas ainda diziam
  "Tentando de novo automaticamente". Agora elas dizem para tentar de novo
  daqui a pouco, e só uma tarefa que está mesmo esperando a próxima
  tentativa diz que o Bardo tenta de novo. Numa janela estreita, o motivo
  embaixo de uma etapa parada quebra de linha em vez de passar da borda.
- **Um vídeo de controle não é gerado duas vezes** (#912): mudar o
  modo ou o cenário de uma tomada e voltar atrás enquanto o vídeo de
  controle era gerado começava a mesma geração de novo, ao lado da
  primeira. Agora a segunda espera a primeira e usa o resultado dela.
- **Salvar espera o agente em segundo plano** (#899): salvar algo enquanto
  o agente gravava podia falhar na hora com "database is locked". Agora
  espera a vez.
- **Uma tarefa que terminou diz quando, e quanto custou** (#880): cada
  linha de **Com falha** e **Encerradas** traz o fim dela e, se pagou um
  provedor, o preço. As tarefas de teste saíram do alto do painel para
  **Configurações › Sobre**.
- **Um modelo que falta não é mais culpa do ffmpeg** (#1019): quando o
  modelo que lê a profundidade das imagens, ou o rosto no visual de um
  narrador, falta ou não roda, a tarefa agora diz isso e o que fazer.
- **Esquecer o nome de um projeto excluído chega ao painel Tarefas aberto**
  (#1039): o nome saía de Custos, mas ficava nas linhas do
  painel até outra coisa mudar. Agora sai dos dois na hora. Em Custos, a
  linha de um projeto excluído quebra, e o nome dele não é mais cortado
  pela data.
- **Uma tarefa que falhou não diz mais o provedor errado** (#1039): com a OpenAI
  ou o Gemini escrevendo, os detalhes de uma falha muitas vezes diziam
  "Claude".
- **Uma tarefa cancelada não mostra mais um custo que foi devolvido**
  (#1039, #1073): quando o provedor cancelava um clipe ou uma ponte antes de
  começar, o custo saía de Custos, mas a linha em Tarefas mantinha o valor.
- **Uma recusa por falta de permissão diz isso** (#538): quando a chave
  ou o plano vale mas não pode fazer o que foi pedido, a tarefa diz isso
  também do plano, e onde conferir em Configurações.
- **Tarefas fecha pelo próprio painel** (#536): em uma janela estreita o
  painel cobre o botão que o abriu, por isso agora tem um **×**.
- **Um modelo posto de volta é encontrado por Tentar de novo** (#536): a
  profundidade das imagens falhava outra vez até o Bardo ser reaberto.
- **Uma checagem de roteiro cancelada para de dizer que está lendo**
  (#1078): o cartão dizia **Lendo o roteiro…** por um instante depois que a
  tarefa era cancelada em Tarefas. Agora a página do vídeo acompanha na
  hora.

### Configurações

- **O que o provedor diz de uma chave recusada aparece inteiro** (#539):
  abaixo de **Testar chave**, uma resposta longa passava da borda da
  janela. Agora ela quebra a linha dentro da chave, em **Chaves e planos**
  e em **Este projeto**.
- **Os passos da chave da ElevenLabs dizem o que a gravação de você
  precisa** (#226): o cartão e o guia listavam só as permissões da
  narração e da música, então uma chave feita por eles era recusada na
  transcrição e na voz de uma captura. Agora também falam de Speech to
  Text, Speech to Speech e Audio Isolation.
- **As Configurações são uma lista com busca** (#906): os lugares ficam ao
  lado, em cinco grupos (Geral, IA, Produção, Publicação e Este projeto),
  e uma busca pelas opções abre o lugar já na que você escolher. Numa
  janela estreita a lista é a página, e um lugar abre por cima dela com um
  caminho de volta; dá para fazer tudo só com o teclado.
- **Chaves e planos em linhas** (#906): cada provedor diz para que serve e
  se a chave está salva, com um botão que abre o campo na própria linha. O
  lugar se chamava **Chaves de API**.
- **As chaves de um projeto nas mesmas linhas** (#973): **Este projeto**
  mostrava o campo de todos os provedores de uma vez. Agora são listados
  como em **Chaves e planos**, cada um dizendo se o projeto usa a chave do
  app ou uma própria; a linha abre no campo, no teste e no orçamento da
  chave. Uma chave que não pode ser lida avisa embaixo da linha, com o que
  fazer.
- **Quem faz o trabalho e Idioma e ajuda são lugares próprios** (#906):
  qual provedor ou modelo faz cada parte do trabalho de IA, e se quem paga
  é a chave ou o plano, saíram da página das chaves; o idioma da
  interface, o modelo do Pergunte ao Bardo e os tours saíram de
  **Aparência**. Links para os lugares antigos ainda chegam.
- **As Configurações têm um lugar para as Checagens** (#878): o aviso de
  reúso, os limites dos trechos citados, o aviso de variedade e a checagem
  de ritmo saíram de **Dossiê** para um lugar, uma página do guia e um tour
  próprios.
  Os números deles são digitados, como os outros das Configurações, no
  lugar de **−** e **+**; links para o lugar antigo ainda chegam a eles.
- **As licenças da mídia encontrada são uma tabela** (#878): cada linha
  diz se a licença é oferecida e se exige crédito, e abre para mostrar os
  termos.
- **Cada configuração se explica uma vez só** (#878): uma linha embaixo
  da configuração diz o que a sua escolha faz, a dica do nome diz o que
  ela é, e **Mais no guia** aparece uma vez ao lado do nome de cada grupo.
  Os temas ficam cinco por linha, ou três e dois com menos espaço.
- **Dá para chegar ao último lugar de Configurações numa janela estreita**
  (#1039): abaixo de 960 px, a lista de lugares passava do fim da janela
  na altura do cabeçalho, e **Este projeto** ficava cortado ou fora de
  alcance. Agora a lista termina junto com a janela, em todos os estilos
  da interface.
- **Verificar espera um programa que exista** (#538): com um arquivo de
  programa escolhido e depois movido, o **Verificar** de um plano rodava
  e falhava. Agora fica desligado até o arquivo ser achado ou outro ser
  escolhido.
- **Quem faz o trabalho diz qual chave falta** (#538): um provedor que
  ainda não pode ser escolhido diz, ao passar o mouse, a chave de que
  precisa.
- **Os botões longos de uma tarefa que falhou quebram a linha** (#538):
  o de tentar de novo depois que o limite volta, com a data, passava da
  borda do painel de Tarefas. Agora ocupa as linhas de que precisa.
- **Os passos da BytePlus ModelArk têm a numeração certa** (#538): uma
  linha que continuava o passo 5 aparecia como outro passo 5.
- **A política de privacidade cita o X e o GitHub** (#538): faltava o X
  entre as redes que recebem o que você posta, e o GitHub como o lugar em
  que o Bardo procura as versões novas. O que é enviado não mudou.

### Modelos

- **Todo provedor nos modelos atuais** (#729): o Claude escreve com o
  **Opus 5.6**, pelo mesmo preço; o JEV ranqueia com a **1.16**; a
  ElevenLabs compõe com o **Music v2.5** (a versão 1 sai do ar em 31 de
  janeiro), confere uma captura com o **Scribe v3** e troca a voz dela com
  o **Voice Changer v2**; o Google lê os vídeos de referência de um estilo
  com o **Gemini Helium**, compõe com o **Lyria 4** (US$ 0,10 por faixa,
  para narrações de até 4:45 em vez de três minutos) e desenha com o
  **Nano Banana 3** por padrão, por cerca de metade do preço do Nano
  Banana 2. O Google marcou o Nano Banana 2 como obsoleto e indica o
  Nano Banana 3 no lugar: quem o tinha escolhido passa a desenhar com o
  Nano Banana 3. O **Gemini Helium** também é um novo modelo principal de
  texto, por metade do preço do Gemini 4 Neon. Os preços de fábrica
  seguem as páginas dos provedores em 22/12/2026; os que você mudou, e os
  custos já registrados, ficam como estão.
- **O plano Claude precisa do Claude Code 2.1.354** (#729): a primeira
  versão que conhece o Opus 5.6. Numa mais antiga, a verificação diz para
  rodar `claude update`.
- **Narrar com o Eleven v4** (#732): **Narração da ElevenLabs**, em
  Configurações › Quem faz o trabalho, escolhe o modelo com que as suas vozes da
  ElevenLabs leem. O **Eleven v4** é mais expressivo, pelo mesmo preço; ele
  não tem **Exagero de estilo** nem **Velocidade**, e os dois ficam
  desligados no formulário do narrador. O **Multilingual v2** continua
  sendo o padrão. Palavras entre colchetes são lidas, nunca interpretadas,
  e as legendas mostram o roteiro como você escreveu.
- **Seedance 2.6 e 2.6 Flash para os clipes das cenas** (#730): os dois em
  720p e 1080p, para clipes de 4 a 30 segundos, direto do BytePlus
  ModelArk e no plano da Higgsfield. Eles recebem as referências da cena
  e, no plano, também o guia de movimento dela. O **2.6 Flash** faz 1080p
  por cerca de um terço do que o Seedance 2.5 custa no ModelArk, e 720p
  por dois terços do 2.5 Flash. Nenhum dos dois faz rascunhos: o Seedance
  2.5 continua para isso, e todo modelo que você já escolheu fica como
  está. A API da Higgsfield ainda não os oferece.
- **Kling 4.0 e 4.0 Flash para os clipes das cenas** (#731): o 4.0 em 720p
  e 1080p, para clipes de 3 a 30 segundos, e o 4.0 Flash em 720p, para 3 a
  20, com uma chave do Kling, na API da Higgsfield e no plano da
  Higgsfield. Os dois recebem as referências da cena, até dez imagens
  contando a da própria cena, e o 4.0 consegue terminar um clipe num quadro
  escolhido, então também faz pontes entre cortes. Eles sempre fazem som,
  sem custo a mais, e o corte e o render o deixam de fora. A chave do Kling que você salvou
  funciona como está, e todo modelo que você já escolheu fica.
- **Plano Claude pelo `claude.cmd`** (#1049): um plano de cenas, ou
  outra tarefa que precisa de uma resposta estruturada, falhava dizendo
  que a chave foi recusada. Agora diz para escolher o `claude.exe`, e
  oferece rodar com a sua chave de API. Com **Quando o limite do plano
  for atingido, usar a chave de API** ligado, vai sozinho para a chave,
  depois da checagem de orçamento de sempre.

### Aparência

- **Todo tema do painel Aparência aceita o clique** (#1096): com Latão e os
  temas Fósforo, a lista termina abaixo do painel, e um clique no último
  tema fechava os dois sem escolher nada.
- **Um aviso em que falta algo tem o botão que leva até lá** (#965): onde
  uma tela dizia "salve uma chave nas Configurações", agora ela diz o que
  falta e tem **Abrir Chaves e planos**, que abre a linha daquele provedor,
  pronta para a chave. Uma conta a conectar tem **Abrir Contas**, a política
  de privacidade, **Abrir Sobre**, uma etapa que outro provedor pode fazer,
  **Abrir Quem faz o trabalho**, e um narrador ou canal a completar, **Abrir
  Narradores** ou **Abrir Canais**, já no do vídeo. Com a chave salva,
  o aviso some quando você volta. Em Ideias, aprovar uma ideia pelo teclado
  deixa o foco em **Abrir vídeo**.
- **Um menu aberto nunca fica coberto, e uma pergunta serve para todo
  passo pago** (#748): a dica do botão ⋯ aparecia por cima da primeira
  linha do próprio menu; agora ela some enquanto o menu está aberto, e o
  mesmo vale para a troca de vídeo, os menus de abas e de visualização e
  o de onde o chat de uma cena aparece.
  Acima de um orçamento ou do teto de um vídeo, ou sem preço conhecido, o
  Bardo pergunta **Continuar mesmo assim?** em vez de *Gerar mesmo
  assim?*, porque o que espera pode ser uma leitura, uma checagem ou um
  post.
- **Dicas longas ficam na janela, os menus de escolha têm a mesma cara e
  o modo aparece inteiro** (#779): uma dica longa, como a do **+N** no
  cabeçalho de um vídeo, agora quebra em linhas em vez de sair de uma
  janela estreita. Os menus que mostram um modelo têm a mesma aparência
  das outras listas ao lado e mostram cada preço inteiro. Nas
  configurações de um vídeo, **Modo** ocupa uma linha própria e não é
  mais cortado; quanto o vídeo inteiro custa nele, e a chave que falta,
  ficam logo abaixo. Um botão pressionado, ligado ou com o menu aberto
  continua legível nos temas de alto contraste.
- **Valores em português ficam inteiros, e os campos deles usam vírgula**
  (#782): com a interface em português, uma linha não termina mais entre
  "US$" e o número, e um campo de valor (o teto de um vídeo, o teto das
  tomadas interpretadas dele, orçamentos, tarifas) mostra 5,00 em vez de
  5.00. Nos dois idiomas, vírgula e ponto são lidos como o mesmo valor.
  Um valor que pode ser milhares ou decimais, como 1.000 ou 1,000, era
  lido como um dólar; agora ele é recusado, com o jeito de digitar.
- **Títulos longos quebram a linha em todas as telas** (#845): numa
  janela estreita, um título com um nome comprido, como o de **Excluir…**
  de um vídeo, passava da borda e ficava cortado, e o mesmo acontecia com
  o rótulo em cima de um campo. Agora eles usam quantas linhas
  precisarem, e o que fica ao lado de um título continua à vista.
- **Nomes longos de seção quebram a linha no Guia** (#843): numa janela
  estreita, um título longo de seção passava da borda e ficava cortado,
  e o mesmo acontecia com os botões para as seções do guia embaixo de
  uma resposta do Pergunte ao Bardo. Agora os dois usam quantas linhas
  precisarem.
- **O cartão do tour sempre mostra os botões** (#840): um passo longo
  podia deixar o cartão mais alto que a janela, com **Próximo** e
  **Voltar** abaixo da borda. O texto do passo agora rola dentro do
  cartão, com uma barra ao lado, pela roda do mouse ou por ↑ e ↓, e os
  botões ficam sempre à vista. A lista de atalhos do teclado rola do
  mesmo jeito.
- **Produtos não corta mais textos numa janela estreita** (#847): na
  Ficha, a origem de uma afirmação e os botões dela, e em Ângulos, as
  marcas de um ângulo e um público de nome longo, passavam do cartão.
  Agora eles vão para a linha de baixo, e os avisos de um ângulo ainda
  sem ranqueamento ou de uma afirmação que a ficha perdeu aparecem
  inteiros. O botão que escreve a ficha agora se chama **Escrever com meu
  briefing**.
- **Nada mais passa da borda numa janela estreita** (#849): botões
  longos (como os que aceitam a política de privacidade, permitem um
  estilo ou exportam um modelo de prompt), preços num menu, uma linha de
  Custos e avisos em Estilos, Clipes, Renderização, Desempenho e
  **Configurações › Aparência** ficavam cortados. Um botão longo agora
  usa uma segunda linha, e o resto quebra a linha. Um tema ainda sem
  ranqueamento diz por inteiro o que fazer.
  Em Custos e Desempenho, as palavras ao lado de um número agora ficam
  na mesma linha dele, e não um pouco abaixo.
- **Todo texto segue os tamanhos do estilo da interface** (#866): os
  nomes de toda lista lateral, os títulos das verificações por IA e de
  muitos cartões, e os valores em **Configurações › Dossiê** tinham o
  mesmo tamanho em qualquer estilo. Na Bancada, os nomes de uma lista
  ficavam maiores que o título do que eles abrem, e no Palco o título de
  uma verificação ficava menor que o conteúdo dela. Uma lista só de
  nomes, como os tipos de **Modelos de prompt**, também ficou mais
  compacta, e cabe mais dela na tela.
- **O título, as abas, os textos e os cartões de uma página começam na
  mesma borda** (#867): o conteúdo ficava 8 px à direita do título, e um
  botão discreto embaixo de um parágrafo, como **Continuar**, um pouco
  mais. O texto digitado num campo de várias linhas agora começa onde
  começa no de uma linha só, e o exemplo dele quebra a linha em vez de
  ser cortado na borda. Em **Narradores**, os controles de uma voz
  terminam todos no mesmo lugar. Campos e botões não se encostam mais
  dentro de uma caixa rebaixada, como **Exportar para outro projeto** em
  **Mundo**.
- **Clicar na beirada de um campo já deixa digitar nele** (#867): o campo
  acendia, mas nenhuma tecla chegava ao texto.
- **Tour desta lista cabe no cartão** (#867): na lista de posts agendados
  que não saíram, o botão vai para baixo do título quando os dois não
  cabem na mesma linha.
- **O que está escolhido parece escolhido, do mesmo jeito em toda tela**
  (#868): escolher uma entre poucas opções tinha quatro visuais, e num
  deles a escolha atual parecia um botão desativado. Agora ela fica em
  relevo num mesmo controle em todas as telas, e com um visto no alto
  contraste. Listas longas, como o formato de um ângulo de anúncio ou
  os tipos do dossiê, abrem num menu. Um filtro ligado, como **Só as que
  aguardam** no dossiê, é uma etiqueta com um visto, e **Mostrar a
  oferta** no cartão final de um anúncio é uma caixa de seleção.
- **Uma lista aberta tem o texto do tamanho do campo** (#868): as
  opções ficavam maiores que o campo na Bancada e menores no Caderno.
- **Posição do texto não quebra mais as palavras numa janela estreita**
  (#915): na Publicação, os seis lugares do texto de uma miniatura
  quebravam no meio da palavra em português (*esquer / da*) no Palco e no
  Caderno. As colunas agora deixam mais espaço para os nomes, e no alto
  contraste o escolhido tem um contorno em vez de um visto.
- **Os orçamentos de Custos fecham a conta** (#873): a linha de um
  provedor agora mostra o que a chave do app gastou, o mesmo valor que a
  barra e a porcentagem medem; antes incluía o que as chaves próprias de
  projetos pagaram (*US$ 14,45 de US$ 10,00 · 79%*). O que essas chaves
  pagaram é dito embaixo da linha e fica contra o orçamento de cada
  projeto na tabela própria, seja qual for o filtro. Os orçamentos em
  alerta, aqui e na navegação, contam também os dos projetos. Provedores
  sem gasto e sem orçamento ficam recolhidos atrás de uma linha, e no
  Palco os cartões embaixo da tabela ficam lado a lado.
- **Custos ficou mais curto de ler** (#974): um mês sem gasto guarda os
  provedores atrás de uma linha, a um clique de **Definir orçamento**; um
  título longo em **Vídeos mais caros** ocupa uma segunda linha antes de ser
  cortado; e o cabeçalho não começa mais com uma *Visão geral* que não
  levava a lugar nenhum.
- **A Visão geral diz qual orçamento está mais perto do limite** (#873),
  embaixo do gasto do mês, com **Abrir Custos** ao lado.
- **Palavras e números ficam inteiros numa janela estreita** (#880): o
  cartão de um número ocupa uma linha só dele em vez de quebrar o rótulo
  no meio de uma palavra, o total do mês nunca quebra dentro do número,
  os dois botões de um orçamento ficam lado a lado, o endereço que o X
  pede fica numa linha própria, e o campo para perguntar de novo ao Bardo
  mostra a dica inteira.
- **Toda amostra fica dentro da moldura** (#880): o desenho do Palco não
  cobre mais o nome dele no painel **Aparência**, e as amostras dos temas
  e dos estilos seguem os cantos arredondados dos cartões.
- **O Tab nunca deixa você olhando para a parte errada da tela** (#886):
  quando **Tab** ou **Shift+Tab** vai para um controle fora da vista, o que
  rola em volta dele anda só o bastante para mostrá-lo inteiro, com o anel,
  em toda tela, nos painéis e no editor. Um clique nunca rola a tela, e o
  ponto até onde você rolou fica até o próximo **Tab**.
- **Canais abre no canal que você usou por último** (#871), não num
  formulário vazio. Um canal novo pede primeiro o nome, o nicho, o idioma,
  o país e o narrador; os outros grupos ficam fechados embaixo, cada um
  com os valores em uma linha, e abrem pelo nome.
- **Salvar funciona igual em todo formulário** (#871): em Canais, Mundo,
  Narradores, Produtos e Estilos ele acende quando há algo para salvar.
  Enquanto está apagado, a linha ao lado diz por quê: nada mudou, ou qual
  campo obrigatório está vazio. Um item salvo que ficou sem um campo
  obrigatório não pode mais ser enviado para salvar. Com o formulário de
  um item novo aberto, ou com alterações não salvas, o botão **Novo**, no
  topo, perde a cor de destaque. Sem projeto aberto, um canal novo avisa
  isso desde o início.
- A linha embaixo do **Tipo** de um produto fala do tipo escolhido; ela
  falava de ideias qualquer que fosse o tipo (#871).
- **Uma janela larga é aproveitada** (#901): a partir de 1600 px de
  largura, Vídeos, a Visão geral, a lista do Mundo, os cortes de um vídeo
  e Custos enchem a janela com cartões e tabelas, em vez de deixar a
  metade direita vazia. Um personagem, um produto, um canal, um narrador e
  a maioria dos lugares das Configurações põem os campos em duas colunas.
  Um roteiro e o guia mantêm a largura em que se lê melhor, no meio. Uma
  janela menor continua como era.
- **Vídeos começa um vídeo e deixa os publicados à parte** (#901):
  **Novo vídeo** abre Ideias, uma escolha acima da lista mostra os vídeos
  de um só canal quando há mais de um, e o que está publicado tem uma
  lista própria, com a imagem, o dia em que foi ao ar e as visualizações.
- **A digitação acompanha você em todo formulário** (#944): em Canais, em
  Mundo e em **Configurações › Aparência**, as letras e os atalhos
  esperavam numa fila atrás de uma tela lenta para montar. Nada mudou no
  visual.
- **Três detalhes do formulário de um canal novo** (#944): um grupo
  fechado abre também pela linha de valores embaixo do nome; uma cor de
  grafismo inválida aparece na tela junto com a linha que diz isso; e o
  tour ilumina os temas e a estética quando fala deles.
- **O que você digita logo depois de Novo vai para o nome** (#947): *Novo
  personagem*, *Novo lugar*, *Novo objeto*, *Novo narrador* e *Novo
  produto* põem o teclado ali, como *Novo canal* já fazia. A janela de
  configurações do vídeo dá menos trabalho para montar, e a lista de
  visuais do Mundo diz que está vazia no idioma da interface.
- **Uma tela vazia diz o que vai nela e traz o botão para isso**
  (#869): num projeto sem canal, Visão geral, Pesquisa, Ideias, Vídeos e
  Desempenho eram uma frase cinza. Agora têm um ícone, o que vai ali,
  por que está vazio e **Criar um canal**, que abre o formulário pronto
  para o nome. Ideias sem ideia tem **Sugerir ideias** com o preço, Vídeos
  sem vídeo tem **Abrir Ideias**, e as listas da biblioteca, Tarefas,
  Custos e as etapas de um vídeo dizem do mesmo jeito. A Visão geral não
  diz mais que não há projeto quando um está aberto. Uma imagem ainda
  não feita tem o ícone de imagem no lugar dela. O tour de boas-vindas é
  oferecido num canto, e a oferta sai quando você abre outra tela.
- **Um Bardo novo mostra o caminho até o primeiro vídeo** (#902): até ele
  existir, a Visão geral tem três passos, **Crie o primeiro canal**,
  **Conecte a IA que vai trabalhar** e **Escolha a primeira ideia**. Cada
  um diz em que pé está e tem um botão, o próximo na cor de destaque, e
  um passo feito em outra tela conta. O passo da IA diz qual chave ainda
  falta, e que voz e imagem podem esperar. Embaixo ficam o tour de 2
  minutos, trazer configurações de outra cópia do Bardo e **Pular**. Os
  passos somem com o primeiro vídeo, e a página Visão geral do guia traz
  de volta os que foram pulados. Quem já tem um vídeo nunca os vê.
- Numa janela estreita, um clique no painel **Tarefas** aberto não aperta
  mais o botão da tela que está embaixo dele (#869).
- No menu de navegação do Caderno, numa janela estreita, o **Tab** e as
  setas passam pelos lugares, e o **Enter** abre um deles. O botão que
  fecha o menu mostra o ícone, que faltava (#934).
- **O Tab fica no que você está vendo** (#931): ele não para mais no que
  um painel lateral aberto, o de tarefas ou o do Pergunte ao Bardo cobre,
  incluindo **Planejar de novo** e o preço dele; fica dentro de um diálogo
  aberto até ele fechar, e então volta para o botão que o abriu; e em
  **Detalhes** de um vídeo de origem, em Destaques, segue de **Link** para
  **Canal** e vai até **Salvar**. O anel fecha dos quatro lados onde uma
  borda o cortava: na barra do título, nos avisos, em **Não vistos** e ao
  lado dos nomes de quem fala numa transcrição.
- **A navegação e as etapas de um vídeo funcionam pelo teclado** (#937): o
  **Tab** para uma vez na navegação, no lugar em que você está, e uma vez
  nas etapas, na que está aberta. As setas, o **Home** e o **End** andam lá
  dentro, pulando as etapas bloqueadas, e o **Enter** ou o **Espaço** abre
  o que está com o anel. Onde só cabe o ícone, o anel traz o nome. Vale em
  todos os estilos da interface, e as teclas estão em **Atalhos de teclado**. O anel também continua quando o mouse só
  se move, e o nome do botão de menu do Caderno não volta mais por cima da
  tela depois de um clique nele.
- **Toda lista abre os itens pelo teclado** (#988): o **Tab** passava
  direto pelas listas de canais, contas, Mundo, narradores, produtos,
  estilos, modelos de prompt, fontes e publicações, e pelas redes de Render e de
  Publicação, e só o mouse escolhia um item. Agora cada lista é uma parada
  só, no item aberto: **↑** e **↓** abrem o anterior ou o próximo, **Home**
  e **End**, o primeiro ou o último, e a lista rola para mantê-lo à vista.
  Home e End também funcionam nas Configurações, no Guia e nas cenas de um
  vídeo. Com algo digitado e não salvo no item aberto, o Bardo agora
  pergunta antes de abrir outro no lugar, por tecla ou por clique: **Salvar
  e abrir**, **Abrir sem salvar** ou **Continuar editando**. Antes, o texto
  sumia sem aviso.
- **Mais lugares perguntam antes de trocar texto não salvo** (#879): o botão
  de item novo, as abas do Mundo (personagens, lugares, objetos), as
  versões antigas de um modelo, outro canal ou outra conta em Contas e um
  item aberto a partir de outra tela descartavam o que estava digitado. Agora
  cada um pergunta antes, como as listas. **Salvar mesmo assim**, num
  narrador ou produto em uso, depois abre o que você tinha pedido. Ir a
  outro lugar e voltar mantém o que foi digitado num modelo, como já era no
  resto do app.
- **Outro projeto pergunta antes de descartar texto não salvo** (#1004):
  abrir outro projeto, pelo seletor, com **Ctrl+K**, por um projeto novo, uma
  pasta ou o vídeo de um anúncio, ou arquivar o aberto, descartava sem aviso
  o que estava digitado em qualquer tela. Agora o Bardo pergunta uma vez, diz
  em quais telas há algo não salvo e oferece **Salvar e abrir**, **Abrir sem
  salvar** ou **Continuar editando**. Uma tela que não pode ser salva vem
  para a frente e diz por quê.
- **A pergunta cobre também ideias, vídeos avulsos e chaves do projeto**
  (#1007): abrir outro projeto descartava uma ideia sendo escrita ou editada
  em **Ideias**, um vídeo avulso novo pela metade e uma chave ou um orçamento
  digitados para o projeto. Agora a mesma pergunta diz onde eles estão, e
  nunca mostra uma chave. Em **Ideias** ela também vem antes de outro canal, e
  antes de outro nicho ou ideia no lugar da que está sendo editada. Os nichos
  digitados em **Pesquisa** ficam com o canal até você pesquisá-los, e um
  vídeo avulso novo continua lá depois que você abre outro. Uma chave ou um
  orçamento é sempre salvo no projeto que está na tela: um orçamento digitado
  depois de trocar de projeto podia ir para outro, ou para nenhum.
- **O que você digita no Dossiê fica guardado** (#1011): uma instrução para
  a pesquisa, um desejo para a bíblia da história, uma pergunta, uma
  entrada, um termo de mídia, a aparência de um candidato e o formulário de
  uma importação declarada se perdiam quando outro vídeo ou projeto era
  aberto, e alguns quando outra entrada ou termo era. Agora cada um fica com
  o vídeo dele, também depois de fechar o Bardo, e um aviso leva aos que não
  estão à vista. O mesmo vale para um pedido digitado no chat de uma cena e
  não enviado, e para o que é particular de quem aparece no vídeo. Um
  arquivo sendo importado continua quando você abre outro vídeo. Em Custos e
  nas chaves de um projeto, um orçamento ou uma tarifa sendo digitados não
  são mais trocados pelos de outra linha: cada linha tem o seu campo, e a
  pergunta antes de abrir outro projeto salva todos.
- **Continuar editando vai ao campo a corrigir** (#1012): quando o que você
  digitou ainda não pode ser salvo, **Continuar editando** agora põe o
  teclado no primeiro campo a corrigir e o traz para a vista, em todas as
  telas que perguntam sobre texto não salvo, e um salvamento recusado faz o
  mesmo. Quando pode ser salvo, o teclado volta para onde estava. **Salvar
  mesmo assim** abre com o teclado nele, a pergunta diz qual projeto vai
  abrir, **Mudar a base** de um arquivo declarado põe o teclado no
  formulário, e um modelo de prompt com texto não salvo volta como você o deixou,
  não no começo dos textos. Depois de salvar pelo teclado, Tab segue a partir
  de **Salvar**, não do alto da janela.
- **Um item abre pelo começo** (#1004): antes ele abria na altura em que
  estava o anterior, com o nome fora da vista. Um clique ao lado da pergunta
  sobre texto não salvo não tira mais o teclado das respostas, e desarquivar
  um projeto não troca mais o projeto aberto.
- **Um item aberto em dois lugares aparece igual nos dois** (#1008): um
  narrador renomeado em **Narradores** do projeto mantinha o nome antigo na
  **Biblioteca global**, e salvar ali trazia o nome antigo de volta. O mesmo
  acontecia com os outros dados e a aparência dele, e com produtos,
  personagens, lugares, objetos, estilos e modelos de prompt. Agora o que
  você não mexeu segue o que foi salvo no outro lugar, e o que você digitou
  continua lá para salvar.
- **Arquivar e Excluir ficam com o teclado** (#1010): abertos pelo menu
  **⋯** de um projeto ou de um vídeo, ou pela lixeira de um projeto
  arquivado, o diálogo deixava o teclado atrás dele, na lista. Agora o
  teclado fica nele, no campo do nome quando é para excluir, e o **Tab** não
  sai dali. **Esc** e **Cancelar** voltam ao botão que abriu o diálogo. Com
  a página rolada, o diálogo de um vídeo agora aparece desde o título, e
  **Projetos arquivados** abre com o teclado na lista.
- **O seletor de projetos pelo teclado** (#1004): Enter e Espaço fechavam a
  lista em vez de acionar o botão ou digitar o espaço, então o nome de um
  projeto novo não aceitava espaço e o Enter não o criava.
- **Mais das listas pelo teclado** (#879): a pergunta sobre texto não salvo
  abre com o teclado numa resposta; **←** e **→** percorrem itens em
  cartões; o **Espaço** nas redes de Render e de Publicação marca a que
  está aberta; as abas embaixo do cabeçalho, como **Canais** e **Contas**,
  são uma parada do **Tab**. O item aberto sempre fica à vista, também
  depois do **Ctrl+K** e quando a janela diminui, e as contas dizem de que
  canal são.
- **Buscar ou ir para acha um lugar pelo nome que ele tem na navegação**
  (#870): digitar *Ideias* ou *Canais e contas* não achava lugar nenhum, e
  o **Enter** abria o Pergunte ao Bardo. Agora cada um é uma linha com o
  ícone da navegação, seguida das abas dele (*Ideias › Pesquisa*), e o
  **Guia** também está lá. Antes de você digitar, o vídeo aberto e o
  próximo passo dele vêm primeiro. A primeira linha, a que o **Enter**
  executa, é a melhor resposta: nunca uma ação que custa dinheiro nem o
  Pergunte ao Bardo enquanto outra coisa responde.
- **Ctrl+K** com o seletor de projetos ou o painel Aparência aberto fecha o
  que estava aberto, em vez de deixá-lo atrás da lista (#870).
- **O teclado não perde mais o lugar no menu de ajuda** (#1049): numa
  etapa que explica muita coisa, descer pelas frases podia deixar o *Mais
  no guia* escolhido logo abaixo da borda, e Tab nem movia as frases. O
  que está escolhido agora sempre aparece.
- **Um clique em Buscar ou ir para sempre abre a linha clicada** (#533):
  um clique logo depois da última letra digitada podia abrir a primeira
  linha da lista no lugar dela.
- **Cada opção de uma lista aberta tem nome** (#533): um leitor de tela
  agora diz cada opção de uma lista como Tema ou Canal. Antes ele lia
  linhas sem nada dentro.
- **As setas e o Esc funcionam em toda a resposta** (#533): depois que o Tab
  estava num botão de uma resposta do Pergunte ao Bardo, ↑ ↓ e Esc não
  faziam nada. Agora seguem dali e voltam ao campo.
- **Configurações diz o que a Barra lateral faz no Caderno** (#533):
  recolhida, ela é um menu ali. O texto prometia ícones em todo estilo da
  interface.
- **A linha acesa do Buscar ou ir para é fácil de ver** (#940): ela tem uma
  barra no começo, na cor do foco, em todo tema. Só o fundo dela mal se
  distinguia do da lista, menos ainda no Alto contraste e no Grafite. E, num
  vídeo que já está no próximo passo, Ctrl+K e Enter não abrem mais os
  vídeos arquivados: o que está no menu **⋯** vem depois do que a tela
  mostra, e não abre a lista.
- **Sete defeitos pequenos** (#940): em Ideias, *Ideia adicionada* quebra a
  linha no painel, em vez de passar da borda. A barra do arquivo de
  configurações do instalador diz o nome do arquivo, com o caminho ao passar
  o mouse. Mundo e Cortes sem projeto aberto usam a página inteira. Com
  **Sem projeto** aberto e nenhum projeto criado, os lugares vazios oferecem
  **Criar um canal**, e não uma lista sem nada para abrir. A Narração, sem
  ninguém para ler o roteiro, tem **Escolher um narrador**. Os títulos de
  Mundo e de Estilos ficam inteiros numa janela estreita: a escolha do tipo
  vai para uma linha embaixo deles. E, em Configurações, a chave do Gemini
  diz que também escreve textos.
- **As entradas do dossiê vêm primeiro** (#969): a revisão das entradas
  agora é o botão **IA** da barra, com a contagem de notas abertas, como
  em Cenas e Clipes, e não mais um cartão acima da lista. **Confirmar
  todas as que aguardam** é o botão em destaque enquanto houver entradas
  aguardando, e **Adicionar uma entrada** quando não houver; os dois
  continuam na barra quando você rola. Os filtros dividem a linha com o
  título da lista, e uma nota da IA em uma entrada é separada por uma
  linha à esquerda, não por uma caixa.
- **Uma janela estreita mantém o título** (#970): o título de um vídeo
  ficava com poucas letras ao lado de **Adiantar…**, que mantinha as
  palavras mesmo apagado. Agora ele vira só o ícone ali, como quando está
  aceso, e a dica diz o nome e por que está apagado. Um lugar das
  **Configurações** aberto por cima da lista volta por uma seta, então o
  nome dele aparece inteiro. O nome sobre um formulário ocupa uma segunda
  linha antes de ser cortado, e a barra embaixo ocupa uma linha só: sem
  espaço ao lado de **Salvar**, *Sem alterações para salvar.* fica na dica
  do botão. Uma chave, um login ou um app que o Bardo não consegue ler do
  Windows diz isso por inteiro sob o campo, onde a marca ao lado do nome
  cortava o texto.
- **Um registro aberto tem o próprio nome no título** (#971): Mundo,
  Narradores, Produtos e Canais, e as abas deles na biblioteca global,
  diziam *Editar personagem* e parecidos sobre o formulário. Agora dizem o
  nome do registro, que muda enquanto você digita. Em Mundo, as imagens de
  referência vêm primeiro e maiores, então um personagem abre pelo retrato:
  acima do nome e da aparência, com **Mostrar todas** depois da primeira
  linha, ou ao lado deles numa janela larga. O
  compartilhamento vai para o fim, e o nome tem embaixo quantos
  vídeos usam o item. Um narrador com aparência e um produto com foto mostram
  a imagem ao lado do nome.
- **Janelas a partir de 1200 px são usadas** (#985): a Visão geral, Vídeos,
  Custos, Desempenho e as contas de rede de um canal deixavam um terço da
  janela em branco até ela ter 1600 px de largura. Agora a ocupam a partir
  de 1200, com cada texto tão curto de ler quanto antes. No Palco, o gasto e
  os canais da Visão geral ficam ao lado dos vídeos onde cabem. Na leitura,
  as cenas ocupam a largura da página: uma cena aberta tem as imagens ao
  lado dos detalhes, e uma janela larga mostra o prompt ao lado da narração.

- **Um nome só para cada coisa** (#879): a ideia de um vídeo é uma
  **ideia** em todas as telas, com **Sugerir ideias** em **Ideias**; *temas*
  são só os assuntos a que um canal sempre volta e as cores da interface.
  Quem lê um vídeo é o **narrador**, nunca uma persona. Os modelos de prompt
  ficam em **Modelos de prompt**, já que *modelos* são os de IA. **Buscar ou
  ir para** ainda acha um lugar pelo nome que ele tinha.
- **Idades que se leem** (#879): *há 5 h*, depois *ontem*, depois *há 3
  dias*, e depois de uma semana a data. Pare o ponteiro sobre uma para ver o
  dia e a hora exatos.
- **Menos números em uma ideia** (#879): o cartão mostra uma confiança só, e
  a certeza do motor em cada motivo fica em **Detalhes**. As linhas de Vídeos
  e da Visão geral dizem **Short** ou **Longo**, sem as medidas.
- **Mensagens que falam do que você pediu** (#879): uma conferência ou
  **Fazer versão** sem chave salva não diz mais que a chave é para gerar
  roteiros ou metadados, um arquivo que um banco de mídia recusou diz para
  escolher outro, e o editor dá o motivo de um clipe que não conseguiu ler no
  idioma da interface. A caixa de busca de uma lista de escolha também fica
  nesse idioma.

- **Janelas largas e tours, os últimos detalhes** (#879): na leitura, uma
  janela de uns 1600 px de largura cortava a narração de uma cena que uma
  mais estreita mostrava inteira; agora a narração mantém a largura e o
  prompt fica com o resto. A partir de 1600 px, um destaque acende como um
  cartão inteiro sob o ponteiro, e **Configurações › Redes** tem as duas
  colunas começando na mesma linha, sob um título que cobre as duas. A luz
  de um tour, e o **Mostre para mim**, rolam até o que está abaixo do fim
  de qualquer página, como as ideias na Visão geral no Palco. O tour dos
  Vídeos começa na lista de vídeos, e um tour deixado no meio devolve a
  lista ou o vídeo que estava aberto; **Mostre para mim** em **Novo vídeo**
  não abre mais um vídeo no lugar. O passo mais longo do tour das Cenas cabe
  sem rolar. O selo do preset de uma conta agora diz **Preset da rede** e
  cabe ao lado do nome. A linha de um vídeo em Ideias só repete o título
  sob o ponteiro quando ele está cortado.

- **Uma coisa só aparece no singular** (#966): *Renderizar 1 arquivos
  agora?*, *Gerar 1 imagens*, *1 clipes estão sem mídia* e outras trinta
  linhas agora dizem um arquivo, uma imagem, um clipe, nos dois idiomas.
  Linhas com várias contagens, como o que há no pacote de um projeto ou o
  que sai ao excluir um projeto, dão cada número depois do nome:
  *Canais: 1 · Vídeos: 4*. Um mês sem gastos em Custos diz isso, em vez de
  contar provedores.
- **Onze defeitos pequenos da segunda revisão** (#975): *Salvar como nova
  versão* em Modelos de prompt fica desligado até algo mudar, e *Descartar
  alterações* só aparece aí. O editor conta uma vez só as cópias leves que
  faz, não as chama mais de proxies, e o primeiro número da régua fica
  livre da agulha. Uma tarefa que falhou não mostra mais a barra cheia,
  diz qual das duas tarefas do dossiê ela era e começa pelo vídeo. O
  índice do guia e os grupos fechados de um canal novo ocupam mais linhas
  antes de serem cortados, a Visão geral diz a etapa de todo vídeo, e a
  navegação avisa onde uma janela baixa esconde lugares. Um corte tem um
  botão só que abre o editor, a Pesquisa diz uma vez quais vídeos mediu, e
  o post de um Short no YouTube diz em uma linha que ele não tem capítulos
  nem miniatura.
- **O botão em destaque é o próximo passo, e fica à vista** (#968): no
  Briefing de um anúncio, **Confirmar o briefing** fica no pé da página
  com o que falta ao lado, e depois **Ir para o roteiro** toma o lugar
  dele. Quando tudo o que foi escolhido está renderizado, Renderização
  destaca **Ir para a publicação**. Clipes abre no primeiro clipe para
  revisar, como Cenas, e segue para o próximo quando você decide. Um vídeo
  de origem com momentos sugeridos abre na aba **Cortes**, com **Manter**
  em destaque. Na Pesquisa, com todos os nichos medidos, **Sugerir
  ideias** no melhor deles fica em destaque, em vez de pesquisar de novo.
  Uma aba ou uma cena que você escolheu continua aberta.
- **O próximo passo aparece numa janela estreita, e o teclado começa onde o
  botão levou** (#879): em Clipes e Cenas, com o painel fechado, o botão
  que o abre vem em destaque e diz **Revisar a cena N** enquanto essa cena
  tem algo para decidir. **Abrir Contas** e **Abrir Sobre**, ao lado de uma
  recusa, levam o teclado ao que abriram. Selecionar o roteiro inteiro com
  Ctrl+A não move mais as notas ao lado, a pergunta sobre um preço que é um
  teto diz "no máximo" como o botão dela, e a linha de conteúdo sintético
  da revisão de um envio quebra em vez de ser cortada.

- **O que espera por você vem primeiro, com o botão à vista** (#1020):
  com textos do Bardo esperando, **Estilos** destacava *Novo estilo
  aprendido*; agora abre no texto mais antigo, com **Aceitar** como botão
  principal. Um personagem do **Mundo** com uma pose a revisar avisa
  abaixo do nome, com o caminho até ela. **Ideias**, na navegação, abre
  nas ideias enquanto alguma espera. Numa janela pequena, **Abrir no
  editor** de um corte fica no pé da página, não sobra mais metade em
  branco ao lado do player, e **Captura** e os vídeos de origem de
  **Cortes** abrem com o próximo botão à vista. Um vídeo de origem aberto
  mostra o nome inteiro acima das abas, e o player dele cabe ao lado do
  painel de tarefas.
- **Um projeto cuja pasta sumiu mantém a lista dentro da janela** (#1020):
  o aviso sobre a pasta ficava embaixo da lista de projetos e, com um
  caminho longo, empurrava *Novo projeto* para fora da janela. Agora ele
  vem primeiro, no espaço da própria lista.
- **Dez pequenos defeitos das telas, e o que sobrou das últimas rodadas**
  (#1021): um narrador ou produto global diz *Global* uma vez só;
  **Ideias** põe dois cartões lado a lado numa janela grande, e com ideias
  à espera o **Aprovar** da primeira é o botão principal. As etiquetas que
  apareciam cortadas em Custos, no Dossiê e em Configurações › Sobre
  aparecem inteiras. **Renderizar** escreve *Ligadas* e o volume do
  tamanho dos outros números, as alegações de um briefing e as notas da
  verificação da narração deixam de ser uma caixa dentro de outra, e a
  variável de um modelo nunca se quebra dentro das chaves. No Caderno,
  numa janela estreita, um próximo passo que custa dinheiro mostra a mesma
  seta dos gratuitos, com o valor.
- **O teclado continua de onde estava** (#1021): o campo de busca e a
  linha de tarefas da barra de título são paradas do Tab; **Desvincular**,
  em Publicação, leva ao campo do próximo link; em Estilos e nas poses de
  um personagem, decidir sobre um item traz à vista o próximo, o texto ou
  a imagem com o seu botão, e depois do último o Tab continua dali. O
  botão de uma pose que espera diz **Revisar** e o nome dela, e o tour do
  editor diz as teclas da linha do tempo.

- **Todo controle diz o seu nome a um leitor de tela** (#529): a navegação,
  as etapas de um vídeo, as linhas e os cartões de todas as listas, os
  botões do editor e os clipes, as legendas e os sons da linha do tempo
  não existiam para o Narrador, ou eram lidos só como "botão". Agora cada
  um diz o que é e como se chama: um campo pelo rótulo e não pelo exemplo,
  um ícone de informação pelo assunto, uma escolha por estar ou não
  marcada, e o *Editar* de um cartão junto com o nome do cartão. Minimizar,
  maximizar e fechar a janela também têm nome. Nada muda de aparência.
- **Um clique em Vídeos abre o vídeo que está sob o ponteiro** (#1058): as
  linhas cresciam conforme as etapas de cada vídeo eram lidas, uma por vez,
  e empurravam as de baixo, então um clique nesse momento podia abrir o
  vídeo de cima. Agora cada linha tem a sua altura desde o começo, nos três
  estilos da interface e em qualquer janela. Para isso, o preço de um passo
  fica sempre ao lado do botão, e os clipes que são rascunhos antes mostram
  dois valores curtos (~US$ 1,40 + ~US$ 3,00), com as palavras na dica do
  botão. A lista de **Cortes** andava do mesmo jeito quando a primeira
  imagem chegava ou um arquivo não era encontrado, e não anda mais: o
  estado de cada vídeo tem ali uma linha própria.
- **O que abre pela barra de título fecha um tour** (#536): os menus da
  barra de título abriam embaixo do cartão do tour.
- **Um clique basta abaixo de um campo que se explica** (#1085): alguns
  campos mostram uma nota só enquanto estão com o teclado, como **Formato**
  nas configurações de um vídeo, o link de uma fonte, **Sempre** em Mundo e
  a maioria das escolhas de um canal. Clicar num controle abaixo deles
  tirava a nota na hora, o formulário subia sob o ponteiro e o clique não
  fazia nada. Agora a nota fica até o botão do mouse ser solto.
- **Um clique na borda de um campo põe o cursor ali** (#1078): um clique a
  poucos pixels da borda esquerda de um campo de uma linha o colocava
  depois da última letra. Agora ele vai para antes da primeira, e na borda
  direita, para depois da última.
- **Nada é cortado numa janela de 640 px em mais três lugares** (#1078): o
  nome do lugar de uma cena, a idade da versão de um modelo de prompt e o
  motivo ao lado do **Salvar** dele, e a última opção do **Tipo** de um
  produto, que ficava sozinha numa segunda linha.

### Cenas compostas

- **O plano de cenas pode propor cenas compostas** (#474): com **Propor
  cenas compostas** ligado no grafismo de um canal (canais novos) ou nas
  configurações de um vídeo avulso, **Planejar cenas** pode trazer um título,
  um número em destaque, uma comparação, uma lista, uma linha do tempo ou uma
  citação onde a narração traz um, já compostos, de graça. O Bardo só fica
  com um número ou uma citação que a narração ou uma entrada confirmada do
  dossiê escreve; qualquer outra cena volta desenhada. Planejar de novo
  também pergunta pelas cenas compostas que você fez ou editou à mão. Com a
  opção desligada, e nos anúncios, o plano é pedido como antes.
- **Uma cena composta mostra a imagem dela em toda lista** (#967): Cenas e
  Clipes, a conversa da cena e a lista de cenas e a linha do tempo do editor
  mostram o último quadro do clipe dela, com todos os elementos no lugar, em
  vez do ícone de imagem que falta. O mesmo vale para um vídeo cuja primeira
  cena é composta, na Visão geral e em Vídeos. No editor e nessas listas de
  vídeos, cenas livres e filmagens encontradas também passam a mostrar um
  quadro do clipe delas. A lista de cenas do editor diz o design de uma
  cena composta em vez do prompt de imagem que ela tinha antes.
- **Cenas e Clipes não se redesenham mais sem parar** (#967) enquanto o plano
  tem uma cena livre com clipe, o que mantinha o processador ocupado.
- **Escolher uma pose ou uma palavra pelo teclado mantém você no lugar**
  (#1048): no formulário de uma cena composta, o teclado voltava ao topo da
  janela a cada pose ou palavra escolhida. Agora ele segue do botão que abriu
  a lista, ou do **Escolher palavra** da pose nova.
- **O progresso de várias cenas compostas não volta mais a cada cena**
  (#1048): Tarefas mostrava 100% no fim de cada cena e depois menos. Agora conta desde o
  começo todas as cenas que faltam compor.
- **Uma cena de produto pode voltar a ser composta** (#536): **Composta**
  não abria nada em uma cena com produto.
- **Trocar o modelo de uma cena composta não guarda linhas vazias** (#536):
  ir para um com menos linhas dizia que havia linhas demais, mesmo com as
  que sobravam vazias.

### Cenas livres

- **Um desenho que se move, escrito para uma cena** (#742): **Livre**
  entra no que uma cena pode mostrar, em todo vídeo que não é anúncio.
  Diga o que a cena deve mostrar, veja quanto escrevê-la costuma custar e
  o máximo que pode, e um modelo de texto a escreve, um navegador do seu
  computador a filma de graça, e os quadros dela são conferidos e
  corrigidos, no máximo duas vezes. A cena diz quem a escreveu, quem a
  conferiu, o que as conferências gratuitas acharam e de onde vem cada
  número na tela. Peça uma mudança com as suas palavras e escolha entre
  as duas versões; quando uma cena não dá certo, nada mais é pago e você
  decide o que fazer com a tentativa. Só essa conferência e os seus olhos
  dizem se um desenho é verdadeiro.
- **Propor cenas livres** (#742), no grafismo de um canal ou nas
  configurações de um vídeo avulso, deixa o planejador de cenas pedir
  algumas. Vem desligado até você ligar, e o plano nunca escreve uma
  sozinho.
- **Configurações › Cenas livres** (#742) mostra os navegadores que
  conseguem filmá-las, com um teste curto e gratuito de cada um e o que
  falhou. **Escrita de cenas**, entre as escolhas de quem faz o trabalho
  de IA, escolhe um modelo só para elas.

### Cenas 3D

- **Mapas em relevo** (#735): **3D** entra no que uma cena pode mostrar,
  em todo vídeo que não é anúncio, depois que o Blender passa no teste.
  Digite um lugar da lista que vem no Bardo, ou uma latitude e longitude,
  e a largura do mapa; **Buscar o terreno** baixa as alturas uma vez, e o
  mapa aparece visto de cima antes de qualquer Blender. Nomes, uma rota e
  a água subindo entram em palavras da narração, e a câmera se aproxima
  voando, gira em volta, segue a rota ou olha ao longe. Cada levantamento
  de onde veio o terreno recebe crédito no post sozinho.
- **Modelos 3D** (#735): mostre um objeto de um arquivo GLB ou USDZ seu,
  com o movimento, a luz e até quatro nomes que o acompanham. O Bardo lê o
  arquivo antes de o Blender abrir.
- **O Blender só desenha quando você pede** (#735), ou quando chega a vez
  em um adiantamento que você começou, e o tempo é dito antes. **Versão
  rápida** desenha com metade do tamanho para avaliar o movimento,
  **Desenhar cenas 3D** desenha todas as que esperam, e um desenho
  interrompido continua do último quadro bom. Mudar um nome leva segundos
  e não desenha nada de novo.
- **Cenas 3D que um modelo de texto escreve** (#736): escolha **Cena
  escrita** e diga o que ela deve mostrar, para objetos e movimentos de que
  você não tem um arquivo. O Blender desenha três quadros, que são
  conferidos e corrigidos no máximo duas vezes; o clipe é desenhado de graça
  quando você pede. Peça uma mudança com as suas palavras, use a nova versão
  ou volte à anterior com o clipe dela. O programa roda isolado dos seus
  arquivos e da rede, e um que veio em um pacote ou em um backup só roda
  quando você desenha aquela cena.
- **Escrever cenas 3D** (#736) escreve todas as que esperam, depois dos dois
  valores de custo. Um adiantamento também as escreve, e **Escrita de
  cenas** escolhe o modelo.
- **Propor mapas em relevo** (#735), no grafismo de um canal ou nas
  configurações de um vídeo avulso, deixa o planejador de cenas propor
  alguns. Vem desligado até você ligar.
- **A política de privacidade diz o que buscar o terreno mostra** (#735): a
  Amazon vê o seu endereço e mais ou menos onde fica o mapa. O Bardo pede
  que você aceite a nova versão.
- **A política de privacidade diz o que mandar escrever uma cena 3D envia**
  (#736): o texto dela, a narração, o programa e três quadros vão para o
  provedor que escreve. O Bardo pede que você aceite a nova versão.
- **Teste do Blender em Configurações › Cenas 3D** (#734), a primeira
  parte das cenas desenhadas em 3D pelo Blender do seu computador. A aba
  o encontra, roda ele isolado dos seus arquivos, das suas senhas, da sua
  tela e da rede, tenta sair desse isolamento e desenha um mapa pequeno em
  cada placa de vídeo. Ela diz qual etapa não passou, e o relatório pode
  ser copiado sem o seu nome de usuário nele.
- **O teste do Blender não culpa mais o disco cheio por engano** (#975):
  um arquivo que não pôde ser lido por um instante, enquanto o Bardo contava
  o que um desenho gravou, aparecia como disco cheio. O Bardo agora olha de
  novo antes e, se ainda não conseguir, diz o que não pôde ler.

### Estratégia

- **A pesquisa mede vídeos da duração dos do canal** (#857): menos de 4
  minutos para um canal de Shorts, 4 a 20 para um de vídeos longos, com
  a mesma cota. Também dá para escolher e pesquisar a outra duração. Um
  nicho guarda um resultado de cada, todo resultado diz qual mediu, e um
  de uma versão anterior diz que é de qualquer duração. Ideias, as ideias
  e o ranqueamento delas leem o do formato delas.
- **De um nicho para as ideias dele** (#857): **Sugerir ideias** em um
  resultado abre Ideias com aquele canal e aquele nicho escolhidos. Nada
  é pedido até você apertar **Sugerir ideias**.
- **Ideias para um Short ou para um vídeo longo, cada uma com a primeira
  frase** (#859): Ideias pergunta para qual formato são as ideias,
  começando no do canal, e pede ao Claude ideias que combinam com ele,
  com a pesquisa daquela duração. Cada ideia vem com as palavras que
  abrem o vídeo, mostradas no card e editadas com o resto; o roteiro abre
  com elas, e o vídeo começa no formato da ideia. Uma ideia que você
  escreve pode ter primeira frase ou não. Um nicho não pesquisado para o
  formato avisa, com um botão para pesquisá-lo.
- **O ranqueamento pergunta se a ideia prenderia o espectador** (#859), a
  partir da primeira frase. A prioridade agora pesa prender o espectador
  em 30%, encaixe em 30%, tendência em 20% e o espaço que a concorrência
  deixa em 20%, com a parte do desempenho passado como antes. As ideias
  que você já tem mantêm os motivos e dizem que não têm primeira frase;
  os outros três pesam nas mesmas proporções, então algumas podem trocar
  de lugar. A política de privacidade diz o que de uma ideia é enviado,
  então o Bardo pede que você a aceite de novo.
- **As ideias aprendem com os resultados do seu canal** (#860): **Sugerir
  ideias** agora conta ao provedor que escreve as ideias como foram os
  seus últimos vídeos na primeira semana, 40 no máximo, para ele propor
  mais do que os melhores têm em comum, sem copiar nenhum. Uma linha
  abaixo do botão diz quantos vídeos contam; sem nenhum, o pedido é o
  mesmo de antes. Os títulos, os nichos e as visualizações dos seus
  próprios vídeos vão para esse provedor, e a política de privacidade diz
  isso, então o Bardo pede que você a aceite de novo.
- **Da ideia aprovada direto para o vídeo dela** (#964): em Ideias, a linha
  que diz que o vídeo foi iniciado tem **Abrir vídeo**, e o card de toda
  ideia aprovada também. As linhas de **Vídeos**, no painel, também abrem
  o vídeo delas, com um clique ou com Tab e Enter. Uma ideia aprovada não
  pede mais ranqueamento, e "Ideia adicionada…" some quando essa ideia é
  ranqueada, aprovada, editada ou descartada.
- **A Pesquisa conta o custo em buscas** (#892): agora o YouTube dá a um
  projeto 100 buscas por dia, por padrão, à parte das 10.000 unidades das
  outras chamadas, então a Pesquisa diz quantas das 100 vai usar, uma por
  nicho fora do cache, em vez de cerca de 102 unidades cada. O tour e o
  guia dizem o mesmo. Em uma janela estreita, **Mais de 7 dias** não
  encosta mais na linha de cima do resultado.
- **A Pesquisa diz quando manteve os números** (#1019): **Pesquisar** com
  todos os nichos com menos de 7 dias terminava sem nada na tela. Agora uma
  linha diz que o Bardo manteve os números, a idade deles e que **Atualizar
  tudo** busca novos.

### Desempenho

- **O gráfico das visualizações do canal dá para ler** (#872): ele ocupa
  a largura toda do cartão, a partir do zero, com as datas embaixo da
  primeira e da última leitura, a maior na escala e a última escrita
  acima dele. Aponte para uma leitura, ou ande com ← e →, para ver as
  visualizações e o momento dela. Com menos de quatro sincronizações, o
  cartão lista os números e a mudança. O gráfico de cada publicação
  funciona do mesmo jeito.
- **As publicações se comparam de relance** (#872): cada uma tem a imagem
  do vídeo e as visualizações sobre uma barra medida pela publicação mais
  vista, e a lista vai por **Mais recentes** ou por **Mais vistas**.
  **Ocultos** fica na linha dos números ao lado.
- **Desempenho conta primeiro o canal, depois a publicação** (#974): o
  gráfico das visualizações do canal fica sob os números dele, e a
  publicação escolhida na lista vem em seguida, aparecendo na tela quando
  você a escolhe. Uma publicação diz uma vez só que foi publicada e quando.
  Um canal sem publicação mostra apenas o que fazer a respeito, e no Palco
  uma janela estreita tem os números dois a dois.

### Modelos de IA de cada vídeo

- **Cada vídeo pode ter os seus próprios modelos** (#607): as
  configurações de um vídeo têm um grupo **Modelos de IA** que escolhe quem
  escreve, quem desenha as imagens, quem anima os clipes e quem desenha os
  guias de movimento dele, cada um com o preço. Enquanto você não escolhe,
  o vídeo segue o canal e nada muda. Um modelo escolhido aparece ao lado
  do nome do vídeo, entra na conta de quanto o vídeo inteiro vai custar e
  vale para o que for feito dali em diante; o que já está feito, e as
  imagens e os clipes que já estão na fila, ficam como estão.
- **Um canal pode ter o seu próprio modelo de texto** (#607), ao lado dos
  modelos de imagem e de vídeo, então um canal pode ser escrito pelo
  Claude e outro pela OpenAI ou pelo Gemini.
- **Modelos de IA de cada vídeo**, em Configurações › Quem faz o trabalho, em
  **Sempre os do canal** faz todo vídeo com os modelos do canal (#607).

- **Os textos na tela dizem a IA que você escolheu** (#1055): cerca de
  setenta textos, com os dos tours, diziam que o Claude escreve, pesquisa
  ou responde, fosse quem fosse o escolhido. Agora eles dizem o provedor
  em uso, o do próprio vídeo quando ele tem um, e o modelo de imagem onde
  contam quem desenha. Uma resposta no chat de uma cena mantém o nome de
  quem a escreveu, e uma tarefa que falhou diz qual provedor deu a
  resposta que não serviu. O guia diz *o modelo de texto* em vez de um
  nome.

### Revisão por IA

- **O que foi escrito pode ser conferido por outro modelo** (#787):
  **Revisão por IA**, em Configurações › Quem faz o trabalho, escolhe quem
  confere um roteiro com o dossiê, o roteiro e os textos de post de um
  anúncio com as afirmações dele, e a mídia encontrada. Começa em **O
  mesmo que escreve**, como antes. Cada opção mostra quanto custa conferir
  um roteiro. Um canal e um vídeo podem escolher os seus.
- **Cada provedor é pago pela sua parte** (#787): quando um modelo escreve
  e outro confere, a estimativa soma os dois, cada um vai na sua chave ou
  no seu plano e no seu orçamento, e Custos tem uma linha para cada. Uma
  chave que falta é dita pelo nome antes de qualquer envio, e nenhum outro
  modelo confere no lugar. Um adiantamento também para ali, e diz que é o
  modelo que confere.
- **Cada conferência diz qual modelo a fez** (#787), ao lado da data,
  inclusive a revisão de mídia e a conferência dos textos de post.
- **Os guias de movimento são conferidos pelo mesmo modelo** (#788): com
  outro modelo em **Revisão por IA**, ele olha a folha de contato do guia e
  diz o que está errado, e o modelo que escreveu o guia corrige, uma vez. A
  linha embaixo de **Criar guia de movimento** diz o custo de costume, o
  máximo que pode custar e quem confere. Em **O mesmo que escreve**, nada
  muda.
- **Um guia de movimento parado no meio paga só o que falta** (#788),
  também quando a primeira resposta não era um guia válido, e rodar de novo
  diz quanto falta pagar.
- A política de privacidade diz o que um segundo provedor recebe, com os
  guias de movimento, então o Bardo pede que você a aceite de novo antes de
  usar o YouTube (#787, #788).
- **Um roteiro pode ser lido por como funciona, não só pelos fatos**
  (#790): o cartão **Revisão do roteiro** faz o modelo da sua revisão por
  IA ler o roteiro frase por frase e deixar notas sobre a abertura, a
  ordem, repetições, o que arrasta, o que é difícil de falar, promessas
  não cumpridas, o final e o texto com cara de máquina. Ela não julga
  fatos, e avisa quando nada mais faz isso. Uma versão em outro idioma é
  lida ao lado do roteiro de origem. Nada muda sozinho.
- **Escrever de novo com estas notas** (#790) envia as notas que você
  deixou abertas ao modelo que escreve, e o roteiro novo espera você
  aceitar. **Dispensar** tira uma nota da frente.
- **Revisões que começam sozinhas** (#790), no canal e no vídeo: cada
  roteiro novo é revisado quando a escrita termina, com o preço na mesma
  estimativa. Desligada até você ligar. Uma que não cabe mais no teto ou
  no orçamento não começa, e diz por quê.
- A política de privacidade diz o que a revisão do roteiro envia, então o
  Bardo pede que você a aceite de novo antes de usar o YouTube (#790).
- **O plano de cenas pode ser revisado antes de você pagar pelas imagens**
  (#793): **Revisão do plano de cenas**, acima das cenas, faz o modelo da
  sua revisão por IA ler cada prompt de imagem ao lado do que a cena diz, e
  procurar prompt que mostra outra coisa, duas cenas seguidas que ficariam
  iguais, pessoa ou lugar descrito de dois jeitos, texto ou outra coisa que
  os modelos de imagem fazem mal, e uma mesma imagem por tempo demais. As
  notas ficam acima do prompt, e **Editar prompt** o abre; nada é
  reescrito.
- **Só as cenas que você muda são lidas de novo** (#793): editar uma cena
  apaga as notas dela e de nenhuma outra, e uma revisão que parou continua
  com o que falta. **Pedir revisão da IA para cada plano de cenas novo**
  roda sozinha depois do planejamento, com o preço no que você vê antes de
  começar. Desligada até você ligar.
- A política de privacidade diz o que a revisão do plano de cenas envia,
  então o Bardo pede que você a aceite de novo antes de usar o YouTube
  (#793).
- **As imagens desenhadas podem ser revisadas por IA** (#791): **Revisão
  das imagens**, acima das cenas, faz o modelo da sua revisão por IA olhar
  cada imagem ao lado do que a cena diz, do prompt e dos retratos usados
  no desenho, e procurar cena errada, dedos a mais, rostos deformados,
  texto quebrado, marcas d'água, personagem diferente do retrato e coisas
  fora do seu tempo. Uma cena com nota mostra **Para olhar**, e as notas
  ficam embaixo da imagem. **Mudar esta imagem** abre o chat da cena com a
  nota escrita; nada é enviado até você enviar.
- **Cada imagem é paga uma vez** (#791): uma revisão que parou continua com
  as imagens que faltam, e uma desenhada de novo é a única lida de novo.
  **Pedir revisão da IA para cada imagem nova** roda sozinha depois de cada
  desenho, com o preço na mesma estimativa. Desligada até você ligar.
- **Antes de animar, as notas graves são lembradas** (#791) ao lado do
  preço dos clipes. Você pode animar mesmo assim.
- **Quem revisa imagens e clipes** (#791, #792), embaixo de **Revisão por
  IA** em Configurações › Quem faz o trabalho, escolhe o modelo principal ou o rápido do
  provedor que revisa.
- A política de privacidade diz o que a revisão das imagens envia, então o
  Bardo pede que você a aceite de novo antes de usar o YouTube (#791).
- **Os clipes podem ser revisados por IA** (#792): **Revisão dos clipes**,
  acima das cenas da etapa Clipes, faz o modelo da sua revisão por IA olhar
  cinco quadros de cada clipe ao lado da imagem de onde ele partiu e do
  movimento que você pediu, e procurar rostos e corpos que mudam, coisas que
  aparecem, somem ou se fundem, outro movimento, quadro que foge da imagem e
  texto quebrado. Clipes editados e pontes de IA também são lidos. Ela vê
  quadros, não o vídeo, e diz isso. As notas ficam embaixo do clipe da cena,
  ou da ponte no editor, e **Mudar este clipe** abre o chat da cena com a
  nota escrita; nada é enviado até você enviar.
- **Cada clipe é pago uma vez** (#792): uma revisão que parou continua com
  os clipes que faltam, e a versão final de um rascunho mostra as notas dele
  em vez de ser lida de novo. **Pedir revisão da IA para cada clipe novo**
  roda sozinha depois de cada clipe, com o preço no que você vê antes de
  começar. Desligada até você ligar.
- A política de privacidade diz o que a revisão dos clipes envia, então o
  Bardo pede que você a aceite de novo antes de usar o YouTube (#792).
- **Uma narração pode ser comparada com o roteiro, palavra por palavra**
  (#795): o cartão **Revisão da narração** lista as palavras puladas,
  repetidas, a mais ou ditas de outro jeito, frases cortadas e silêncios
  longos, cada nota com o tempo e **Tocar daqui**. O que soa igual em voz
  alta, como "1943" ou "US$ 5", não vira nota. Uma narração com voz do
  Google já foi ouvida, então a revisão dela não envia nada; as outras são
  ouvidas uma vez pelo provedor escolhido em Transcrição, com o preço
  mostrado antes. Ela também pode começar sozinha a cada narração nova,
  desligada até você ligar.
- A política de privacidade diz o que a revisão da narração envia, então o
  Bardo pede que você a aceite de novo antes de usar o YouTube (#795).
- **Os textos do post podem ser lidos antes de publicar** (#796): **Pedir
  revisão da IA**, na etapa Publicação, faz o modelo da sua revisão por IA ler
  o título, a descrição e as tags de cada rede, a miniatura e os capítulos
  ao lado do que é dito no vídeo. Ele deixa notas sobre promessas que o
  vídeo não cumpre, título e miniatura que dizem a mesma coisa, primeira
  linha desperdiçada, tags de outro assunto, capítulos com o nome errado,
  tom que não combina com a rede, erros de escrita e texto de miniatura
  difícil de ler pequeno. **Editar** leva ao campo. Só fica desatualizado o
  que você muda, e nenhuma exportação ou envio espera pelas notas.
- **Uma revisão para um lote inteiro de cortes** (#796): **Agendar…** revisa
  os textos de todos os vídeos em uma tarefa, com um preço só, e o preço de
  um novo conjunto de textos pode incluir a revisão dele, no canal ou no
  vídeo que a ligar.
- A política de privacidade diz o que a revisão dos textos do post envia,
  então o Bardo pede que você a aceite de novo antes de usar o YouTube
  (#796).

- **As entradas que uma pesquisa escreveu podem ser revisadas com as notas
  dela** (#794): na aba Entradas de um dossiê, **Pedir revisão da IA** faz
  o modelo da sua revisão por IA ler cada entrada que aguarda ao lado das
  notas da pesquisa de onde ela foi escrita. Ele marca as linhas em que nenhuma nota
  sustenta a entrada, em que as notas dizem outra coisa, em que um número,
  uma data ou um nome é diferente, em que duas entradas se contradizem e em
  que um mito está marcado como fato. Ele lê as notas e não as páginas, e
  diz isso. Não confirma nem muda nada.
- **Confirmar todas as que aguardam** (#794) agora também pula as entradas
  com uma nota grave da IA ainda aberta, e diz quantas. Cada uma ainda pode ser
  confirmada na própria linha.
- **Pedir revisão da IA para as entradas de cada pesquisa** (#794), em
  **Revisões que começam sozinhas**, faz isso quando uma pesquisa termina,
  com o preço na mesma estimativa. Desligada até você ligar.
- A política de privacidade diz o que a revisão das entradas de um dossiê
  envia, então o Bardo pede que você a aceite de novo antes de usar o
  YouTube (#794).

- **Um modelo de texto pode escrever uma cena como página, e corrigi-la**
  (#741): a segunda parte das cenas livres, ainda sem nada na tela para
  começar uma. O Bardo pede a página ao modelo, recusa o que não permite,
  filma seis quadros e pede a um modelo que olhe para eles, com no máximo
  duas correções. Cada chamada é paga uma vez, mesmo que o Bardo feche no
  meio. Tempos novos ou cores novas filmam a cena de novo, de graça. A que
  não sai direito volta a ser o que era e não paga mais nada. Adiantar um
  vídeo também faz as etapas novas.
- A política de privacidade diz o que escrever uma cena livre envia, então
  o Bardo pede que você a aceite de novo antes de usar o YouTube (#741).

- **Um personagem do Mundo pode ter uma folha de poses** (#823): a primeira
  parte dos personagens com poses. O Nano Banana 3 desenha o personagem em
  repouso, depois em outras poses, depois com a boca aberta, com fundo
  transparente. Cada uma das três etapas mostra a estimativa e espera você
  manter as imagens da anterior. Cada imagem é paga uma vez, mesmo que o
  Bardo feche no meio, e uma recusada ou perdida pode ser pedida de novo. Uma
  cópia, uma cópia vinculada, um arquivo de projeto e um backup levam a
  folha.
- **A folha de poses tem sua seção no Mundo** (#824): em um personagem salvo,
  visual por visual, **Folha de poses** conduz os três passos, cada botão com
  o preço. Escolha uma pose para vê-la grande, com as bocas sobre ela,
  paradas ou falando; mantenha, descarte, desenhe de novo ou remova, e
  descreva poses suas. Desenhar uma pose de novo diz também quanto as bocas
  dela vão custar, e a seção diz o que olhar em uma imagem, o que foi
  recusado e o que pode ter sido cobrado. Sem uma chave do Gemini, ou com
  suas imagens desenhadas por outro modelo, ela diz o que falta e quanto
  custa. Um arquivo de item deixa as folhas de fora, e avisa ao ser salvo.
- A política de privacidade diz o que desenhar uma folha de poses envia,
  então o Bardo pede que você a aceite de novo antes de usar o YouTube
  (#823).
- **Uma cena composta pode mostrar um personagem que fala** (#825): o
  Bardo desenha o personagem de uma folha de poses de pé na cena,
  trocando de pose nas palavras que você escolhe, com a boca acompanhando a
  narração, sobre um lugar do Mundo ou o grafismo do canal, com um título e
  até três linhas ao lado. É feito no seu computador, de graça, e arrumado
  para cada formato, inclusive na exportação para anúncios.
- **Uma pose nova chega aos vídeos que a mostram, e só aos que ainda não
  saíram** (#825): mantê-la compõe as cenas deles de novo, de graça. Um
  vídeo publicado ou exportado fica com as imagens com que saiu até você
  usar **Voltar a seguir o canal**.
- **O que uma cena mostra não é removido por engano** (#825): remover uma
  pose, uma folha, um personagem ou um lugar que uma cena composta usa é
  recusado, com os nomes dos vídeos. Vídeos arquivados não impedem, e ficam
  com as imagens deles. Um arquivo de projeto leva todas as imagens que as
  cenas mostram, inclusive as globais.
- Um item global do Mundo pode ter a imagem desenhada antes de existir
  outro arquivo global: numa instalação nova o Bardo recusava, dizendo que a
  pasta não foi encontrada (#825).
- **Personagem entra nos designs de uma cena composta** (#826): escolha quem
  fica em cena, coloque cada pose em uma palavra, decida o lado, se a boca
  acompanha a voz e o que fica atrás, e escreva um título e até três linhas,
  se quiser. A prévia acompanha cada mudança, e tudo é de graça, inclusive em
  anúncios. Sem nenhum personagem pronto, o formulário diz como desenhar um e
  abre o Mundo ali; para um desenhado em outro estilo, oferece a folha no
  estilo do vídeo ou o caminho para desenhá-la.
- **O Bardo avisa quando um personagem precisa de você** (#826): o Mundo diz
  quantas cenas são compostas de novo ao manter uma pose nova, uma cena diz
  qual imagem falta e se isso impede o render, e o editor e a revisão do
  render dizem quando a boca não acompanha a voz porque o clipe ou a narração
  mudou de lugar.
- **O plano de cenas pode colocar seu personagem em cena** (#827): com
  **Propor cenas compostas** ligado, um personagem escolhido em Quem aparece
  cuja folha de poses no estilo do vídeo tem duas poses ou mais em uso pode
  abrir o vídeo, perguntar algo a quem assiste ou comentar, trocando de pose
  nas palavras que o plano escolhe, com a imagem do lugar da cena atrás. É
  composta de graça, abre no mesmo formulário e volta a Desenhada com um
  clique. Sem um personagem assim, e em todo anúncio, o plano é pedido como
  antes.
- A política de privacidade diz que planejar as cenas envia o que essas poses
  mostram, então o Bardo pede que você a aceite de novo antes de usar o
  YouTube (#827).
- **Uma folha de poses pode ser desenhada pelos modelos da OpenAI** (#828):
  antes de a primeira pose ser mantida, **Modelo** oferece o GPT Image 2.6
  Sunburst e o Flare ao lado do Nano Banana 3, por onde toda folha continua
  começando. Os dois dizem *ainda não comparado*: ninguém os comparou em
  manter um personagem igual de uma pose para outra. O preço acompanha o
  modelo, e a primeira pose que você mantiver o define para a folha inteira.
- O Bardo pede à OpenAI que não guarde os pedidos que enviam uma imagem a
  ela, em toda imagem desenhada a partir de outra (#828). A OpenAI os
  guardava por 30 dias.
- A política de privacidade diz que uma folha de poses pode ser desenhada
  pela OpenAI, então o Bardo pede que você a aceite de novo antes de usar o
  YouTube (#828).
- **Uma revisão recusada é esquecida quando você volta das Configurações**
  (#1036): "a chave não está salva" continuava embaixo do botão depois de
  você salvar a chave ou escolher outro modelo.
- **O cartão de um corte e a pergunta embaixo dele mostram a mesma duração**
  (#1036): o que falta ler não era igual nos dois.
- **O *Mostre para mim* do Pergunte ao Bardo acende *Fazer o final*** (#1036):
  uma resposta sobre rascunhos só conseguia abrir Clipes.
- **O tempo digitado ao alinhar um arquivo com o link é o que toca** (#1036):
  *Reproduzir* continuava do momento anterior até você sair do campo.
- **O player de um vídeo de origem mantém os botões na janela** (#1036) com a
  imagem grande, numa interface ampliada ou num lugar estreito.

### Os dez primeiros segundos de um Short

- **Um Short abre mais rápido** (#862): até o segundo dez, o plano de cenas
  troca a imagem a cada 2 a 4 segundos, mais ou menos, e a primeira cena
  mostra o que as primeiras palavras dizem; depois disso, e em vídeos longos,
  as cenas duram de 4 a 8 segundos, como antes. Um vídeo com duração própria
  abre do mesmo jeito. Uma cena continua começando numa frase, então o
  roteiro de um Short é pedido com frases curtas no começo. Vale para todo
  plano feito de agora em diante; um plano que você já tem não muda. Um
  modelo de prompts de imagem que você nunca editou passa ao novo padrão, e
  um que você editou pode usar `{{scene_pace}}`.
- **O gancho animado é feito com o Kling 3.0 em 1080p** (#862), em vídeos
  novos: mais nítido, e na duração de cada cena, a partir de 3 segundos, onde
  o Kling 2.6 em 720p fazia 5 ou 10. **Custa mais:** o gancho de um vídeo
  novo sai por cerca de US$ 1,10 a 1,40, onde saía por 0,40 a 0,65, e um
  Short desenha uma ou duas imagens a mais. Se você definiu um teto ou um
  orçamento próximo do que um vídeo custava, um vídeo novo pode chegar nele,
  e o Bardo pergunta antes de seguir. O preço ao lado de cada modo, e o de
  adiantar um vídeo, já contam isso.
- **Um vídeo já começado continua com o Kling 2.6** (#862), no gancho e no
  preço. As configurações dele dizem isso, com quanto o vídeo inteiro
  custaria no modelo novo e um botão que o passa para ele. Para usar o modelo
  antigo num vídeo novo, escolha o Kling 2.6 em 720p em **Modelos**, ou um
  modo mais barato.

### Texto de abertura nos Shorts

- **Um Short novo abre com a primeira frase na tela** (#863): por 3
  segundos, perto do alto, a primeira frase da ideia aparece sobre a imagem,
  encurtada para caber, para quem assiste sem som. Ela não encosta nas
  legendas, nos créditos nem no que as redes desenham. **Texto e ritmo**, uma
  aba nova do editor ao lado de Cenas, muda o que ela diz, a deixa o tempo
  todo ou a desliga, cada coisa em um passo de Desfazer, e avisa quando a
  frase só repete a primeira legenda. É de graça.
- **Os vídeos que você já tem não mudam** (#863): eles, os vídeos longos e as
  ideias sem primeira frase começam sem ela, e também um Short que abre com
  uma cena composta ou livre, que já traz texto. Dá para ligar em qualquer
  um.
- **Uma versão em outro idioma recebe a frase adaptada** (#863), junto com o
  roteiro e no mesmo pedido. A política de privacidade agora diz o que fazer
  uma versão envia, e por isso o Bardo pede que você a aceite de novo antes
  de usar o YouTube.

### Três títulos para o YouTube

- **Escrever metadados traz três títulos para o YouTube** (#861), escritos
  para um Short ou para um vídeo longo, cada um por um caminho: o que está em
  jogo, a pergunta que o vídeo responde e o fato mais forte dito de forma
  direta. O motor de decisão (JEV) escolhe o que o seu público escolheria e o
  vídeo cumpre, e ele vai para o campo. Os outros ficam embaixo, cada um com
  o botão **Usar**, e continuam lá quando você escolhe um ou digita o seu.
- **Nada espera pela escolha** (#861): sem a chave da TypeSafe, ou quando o
  motor não responde, vale o primeiro título. A escolha está no preço do
  botão e custa bem menos de um centavo de dólar. A política de privacidade
  (versão 52) diz o que o motor lê.
- **Os títulos de um vídeo longo podem ser copiados para um teste no YouTube
  Studio** (#861), que compara até três e fica com o que traz mais tempo de
  exibição.
- Anúncios e cortes continuam com um título. Um modelo de metadados que você
  editou mantém o texto dele, e um que traz um título só funciona como antes.

### Captura

- **Toque a sua gravação na Captura, com as tomadas na onda** (#972): a
  gravação toca no alto da etapa, com imagem e som, a partir de uma cópia
  leve feita uma vez. Cada tomada tem uma marca onde começa, e selecionar
  a marca leva até a tomada. Os três cartões que ficavam ali viraram uma
  linha: o arquivo, a voz, quanto as tomadas interpretadas custaram
  comparado ao teto, e a tomada de teste.
- **Cada tomada mostra uma imagem e em que ponto está** (#972): *Vídeo de
  controle a aprovar*, *Prompt a escrever*, *Rascunho para revisar*. O
  botão do próximo passo se destaca perto do texto, pois as etapas prontas
  se recolhem em uma linha, e um botão apagado diz qual passo vem antes.
  Se o arquivo da gravação sumiu, o player avisa e as tomadas
  ficam.
- **A Captura mantém o player à vista** (#879): selecionar a marca de uma
  tomada rola a página em direção a ela só até onde o player da gravação
  continua na tela; uma linha abaixo da onda diz qual é, e **Ir para a
  tomada** leva até ela. **Abrir a edição**, abaixo de uma tomada em uso, abre o
  editor na aba Mídia, onde está o clipe. Uma tomada não oferece mais
  **Analisar** quando o arquivo da gravação sumiu.
- **A marca de informação do botão pago de uma tomada fica ao lado dele**
  (#1047): ela caía sozinha na linha de baixo quando a linha era curta.
- **Cada tomada diz o seu nome a um leitor de tela** (#539): os botões de
  uma tomada ficam num grupo chamado "Tomada 1", "Tomada 2" e assim por
  diante, e dá para distinguir dois botões **Aprovar**.

### Render e Publicação

- **Digitar a data de um post não fecha mais o Bardo** (#1091): no Windows,
  digitar o ano algarismo por algarismo fechava o app no terceiro.
- **Assista ao vídeo no Render, na Publicação e na página de um corte**
  (#905): o Render toca o vídeo como está agora para a rede escolhida, no
  formato dela e com as legendas e os créditos, sem renderizar nada; quando
  o arquivo dessa rede está pronto e em dia, toca o arquivo, e o título diz
  qual dos dois é. A Publicação toca o arquivo que vai ser publicado, junto
  dos textos do post. Um corte toca ao lado dos ajustes dele e muda com
  eles. **Abrir a edição** abre o editor no mesmo ponto.
- **A contagem do Render é o que você marcou** (#874), seja o que for que
  segure a renderização. A linha diz o que ela espera ("4 de 5 escolhidas ·
  esperando 2 cenas") e traz o botão que resolve: **Compor agora (2)**
  compõe as cenas e o cartão final, de graça. Uma cena que precisa de você
  tem a própria linha, com um botão que a abre.
- **Uma caixa de seleção por rede** (#874), na lista, no Render e na
  Publicação. O painel ao lado diz **Incluída** no título.
- **Escrever todos de novo e Escrever este de novo** (#874): a Publicação
  agora escreve de novo o título, a descrição e as tags de uma rede só e
  deixa as outras como estão, com o preço no botão. Os dois perguntam antes
  quando vão substituir palavras suas, também as que ainda não foram salvas.
- **O painel de uma rede começa pelo post** (#874): a miniatura, o título ou
  a legenda cortados mais ou menos onde um celular corta, e a conta. As
  redes não publicam onde cortam, então é uma aproximação.
- **A Publicação diz os números em uma linha** (#874), acima das redes. Numa
  janela estreita ela quebra entre palavras, e o título de uma nota da
  revisão por IA também: os botões dela descem quando não cabem ao lado.
- **O Bardo avisa quando um vídeo está sem música, miniatura ou capítulos**
  (#856). A revisão do render avisa de uma narração sem música embaixo, a
  faixa de música vazia do editor tem **Ir para a música**, e a etapa
  Narração oferece a música quando já há narração. Na Publicação e na
  revisão do envio, o post do YouTube de um vídeo longo diz o que falta
  entre miniatura e capítulos, com um botão até cada cartão. Adiantar um
  vídeo passa por eles e os lista com o que você não viu. Nada espera por
  nenhum deles; deixar muda a faixa de música vazia, ou tirar os capítulos
  da descrição, diz que é de propósito.
- Nomes de capítulos quebram em linhas numa janela estreita, onde eram
  cortados em poucas letras, a linha de uma rede não tem mais um espaço
  vazio nos temas monoespaçados, um "?" não fica mais sozinho numa linha de
  uma lista, e a pergunta acima do teto de um vídeo diz quando o passo não
  soma nada a ele (#856).
- **A pergunta sobre o orçamento abre embaixo do botão** (#934): escrever
  os capítulos de um vídeo longo, ou o texto ou o fundo da miniatura dele,
  acima de um orçamento ou do teto do vídeo, pergunta logo abaixo do botão
  apertado, e o cartão rola para mostrar a pergunta inteira. Ela abria mais
  acima no cartão, fora de vista numa janela estreita.
- **Um botão que não consegue fazer o trabalho diz o motivo logo abaixo**
  (#871): **Escrever capítulos**, **Escrever com o Claude**, **Desenhar um
  fundo**, **Aplicar** e **Salvar miniatura** diziam no topo do cartão. E
  **Desenhar um fundo** usa o prompt como você o digitou: um ainda não
  aplicado era recusado como se não houvesse nenhum.
- Numa janela estreita as etapas de um vídeo se aproximam antes de a última
  ser cortada, então o olho dela aparece inteiro, e o gasto do mês na Visão
  geral diminui de tamanho para ficar numa linha só (#934).
- **Publicar começa pela publicação** (#984): logo abaixo do nome da rede
  escolhida, uma linha diz em que pé está o post e um botão vem em
  destaque: **Abrir Render**, **Revisar envio**, **Exportar**, o
  campo do link do post, o que um envio agendado, parado ou com falha
  oferece, ou **Abrir publicação**. **Exportar** ali exporta só aquela
  rede, e uma rede sem a conta conectada tem **Conectar a conta** ao lado.
  O que a rede pede que você diga sobre conteúdo sintético, e a miniatura
  ou os capítulos que faltam, também aparecem ali; os textos, os capítulos,
  a miniatura e o arquivo que vai sair vêm depois.
- **Publicação não diz mais Pronta para um arquivo que sumiu ou está
  desatualizado** (#962): uma rede cujo arquivo renderizado foi movido ou
  apagado diz **Arquivo sumiu**, não pode ser exportada nem enviada e tem
  **Abrir Render** para renderizar de novo; em Render, a caixa dela
  já vem marcada. Um arquivo renderizado antes de a edição ou o preset
  mudar diz **Desatualizada** e ainda exporta como está, depois que você
  confirma quantos dos escolhidos estão assim. As etapas e a Visão geral
  dizem o mesmo, adiantar um vídeo renderiza de novo um arquivo que sumiu
  antes de exportar, e o tour de Publicação fala do arquivo antes dos
  textos, que uma janela estreita mostra sem ele.
- **Publicação mantém o post dentro do painel numa janela estreita**
  (#994): em Palco com 640 px de largura, a legenda, as tags, **Copiar** e
  **Escrever este de novo** passavam da borda direita.
- **Um post que o Bardo vai enviar aceita outro horário** (#879): um Reel
  ou um post no X agendado no Bardo tem **Mudar horário** ao lado de
  **Parar**, como um vídeo agendado no YouTube. Se o arquivo já foi enviado
  antes da hora, só o horário muda. Enquanto a conta dele não estiver
  conectada, o post avisa, porque falharia na hora.
- **Publicar diz o que vale para cada post** (#879): uma exportação mais
  antiga que a última mudança do vídeo avisa, com **Abrir Render** ao
  lado; um vídeo agendado no YouTube não pede mais primeiro uma conta de
  que não precisa para ficar público; um post que já está no ar oferece
  **Enviar de novo**; e uma recusa não é dita duas vezes. Quando toda rede
  que falta precisa ser renderizada de novo, a etapa Publicação avisa. Render
  não sugere mais uma conta para enviar ao Kick, para onde o Bardo não
  envia.
- **Marcar como publicado leva ao link** (#1019): sem link colado, ou com um
  que não é de um post na rede, o teclado vai para o campo e o motivo fica
  logo abaixo dele. **Trocar link** abre com o teclado no campo, Enter nele
  salva o link, e o teclado segue para **Abrir publicação**.
- **Salvar os ajustes de uma rede mantém a escolha das outras** (#535):
  no Render, isso marcava de novo as redes que você tinha deixado de
  fora.
- **Mudar a base de uso de um arquivo aparece na hora** (#534): depois de
  declarar um arquivo com outra base em Dossiê › Mídia, Render e Publicação
  continuavam dizendo que o vídeo estava em dia até outra coisa mudar.
  Agora avisam que ele está desatualizado assim que muda a base, um arquivo
  declarado ou um crédito na tela. Quando a mudança é recusada, o motivo
  aparece no formulário, acima dos botões, e não mais no topo da aba, fora
  da vista.
- **O dossiê não diz mais que está ocupado depois de terminar** (#534): uma
  mudança recusada durante uma pesquisa deixava o aviso na tela depois que
  a pesquisa acabava, e a linha em Perguntas em aberto saía cortada em uma
  janela estreita.
- **Uma pesquisa que não pode começar diz o motivo ao lado do botão**
  (#534): sem chave salva, **Pesquisar** e a bíblia da história do dossiê
  escreviam o motivo no topo da página, fora da vista, e pareciam não
  fazer nada. Uma pergunta em aberto recusada também diz o motivo no cartão
  dela, e o cartão avisa quando está cheio.
- **O Ctrl+K abre a linha acesa pelo que você digitou** (#534): com o
  ponteiro parado onde uma linha dos resultados aparecia, Enter abria essa
  linha em vez da primeira.
- **Um provedor que para por cota não é mais confundido com o YouTube**
  (#534): o motivo de uma tarefa parada falava da cota diária do YouTube,
  qualquer que fosse o provedor. Agora diz para conferir o plano e o
  crédito dele ou tentar de novo mais tarde.
- **O tour do dossiê abre a aba de cada passo** (#534): com as entradas na
  tela, os passos sobre as marcas e a pesquisa acendiam a página inteira. O
  aviso do que foi feito em uma aba também some quando você abre outra, e
  *Fatos e ficção juntos* não ocupa mais a largura do cartão.
- **Desempenho só diz que todas as publicações estão sincronizadas quando
  uma sincronização já leu cada uma** (#534).
- **Uma chave que falta só é pedida onde falta** (#534): depois que Cenas
  pedia a chave de quem planeja as cenas, as outras etapas do vídeo
  continuavam pedindo. Em inglês, com a OpenAI escrevendo, o texto do
  aviso também estava errado ("a OpenAI key").
- **Publicar diz o motivo, e no lugar certo** (#537): ao repetir cada
  verificação da etapa apareceram pequenas falhas, agora corrigidas.
  - Um envio que a rede recusou do jeito que foi, por ser repetido, por
    exemplo, mostra o motivo dado pela própria rede, e um recusado por falta
    de permissão diz o que conferir naquela rede, também em Tarefas, onde
    falava de uma chave.
  - Uma conta que não pode ser removida enquanto está conectada avisa no
    cartão dela, não no fim da página.
  - Depois de confirmar um envio numa revisão longa, o andamento do post
    aparece na tela. O campo que o impede de começar também: uma capa,
    um horário ou uma conta de marca digitados errado.
  - Um envio que acabou de terminar não aparece mais, por um instante, como
    falha dentro do Bardo.
  - O limite de rascunhos do TikTok diz quando o próximo pode sair também
    sob um rascunho já enviado.
  - O fuso sob a data de um post é o daquela data, antes ou depois de uma
    mudança de relógio.
  - **Editar** numa observação sobre a miniatura ou um capítulo traz o campo
    para a tela, e **Enter** salva o nome de um capítulo.
  - A etapa procura de novo os arquivos renderizados cada vez que abre, e
    não diz mais duas vezes que a miniatura está salva.
- **Exportar para anúncios faz a profundidade que usa** (#537): um anúncio
  com movimento de câmera por profundidade falhava nos formatos para
  anúncios quando os mapas de profundidade ainda não existiam. Uma imagem
  cuja profundidade não pode ser lida vai sem ela, e a exportação diz
  quantas são.
- **Custos acompanha o mês** (#537): deixada aberta na virada do mês, a tela
  abre no mês novo. Um mês que você escolheu continua.
- **A Visão geral acompanha uma tarefa que terminou** (#537): de vez em
  quando ela continuava dizendo que o Bardo trabalhava num vídeo cujo post já
  estava no ar, até você abrir outra tela.
- **O motivo de uma gravação não ser importada fica à vista** (#537): em
  Narração, uma gravação ou uma captura que não podia ser importada, por
  falta de uma chave, por exemplo, avisava no topo da página, longe do
  botão.
- **As tabelas do Guia não cortam palavras** (#537): uma coluna curta ao lado
  de uma longa partia "Instagram" em dois.
- **Uma conta com o acesso retirado avisa uma vez só** (#537): depois de
  **Verificar**, o cartão dela dava o mesmo motivo duas vezes. E os passos
  para gerar o token do Instagram, no Guia, não contam mais o passo 3 duas
  vezes.
- **Um duplo clique em Mudar horário deixa o teclado na data** (#537): o
  segundo clique o tirava de lá, e o que se digitava se perdia.
- **Um Reel agendado diz o horário enquanto o Instagram o processa** (#537):
  ele dizia que o Bardo publicaria assim que ficasse pronto. No X também.
- **A pergunta antes de um render ou de uma exportação recebe o teclado**
  (#536): Enter responde, e **Voltar** devolve o teclado ao botão que
  perguntou. Antes, o Tab dava a volta na janela inteira para chegar lá.
- **O som para ao sair de Render ou de Publicação** (#536): ir de uma para a
  outra deixava o vídeo tocando.
- **Disco cheio agora é dito** (#536): um render, um backup ou um arquivo
  para um gerenciador de anúncios que fica sem espaço diz que o disco está
  cheio, e não mais que algo deu errado dentro do Bardo.
- **Pequenos defeitos achados pelo QA de ideias, dossiê e publicações**
  (#1069): o que um *n deixados de fora* ou **Detalhes** aberto diz some
  com o botão dele quando a página rola, e uma dica some quando a janela
  muda de tamanho. **Editar movimento** em Clipes e **Escrever minha
  ideia** rolam até o campo que abrem. No tour de Render, *Ajustes deste
  vídeo* e *O último arquivo* entram na tela e acendem. Com 60 termos de
  mídia, **Adicionar termo** diz por que está cinza. No Guia, *Nesta
  página* marca a seção que está na tela. O envio não diz mais que o
  conteúdo sintético foi declarado com a caixa desmarcada. Um Reel sem
  números dois dias depois da publicação diz que o Instagram ainda não deu
  nenhum, e um que não é mais encontrado diz só isso.

### Clipes e cortes que dizem uma coisa só

- **Um vídeo de origem sem som não se contradiz mais** (#1075): a lista
  diz **Sem som** onde dizia *Lido em parte*, o corte aberto diz que
  ninguém fala nele, e a revisão do render diz **Legendas: Nenhuma** onde
  dizia *Ligadas*.
- **Um vídeo do YouTube que o Google não consegue abrir é tratado como
  tal** (#1075): uma busca por link que o Google recusa diz que o vídeo
  pode ser privado, não listado ou ter saído do ar, em vez de "uma
  resposta que o Bardo não entende". As palavras do Google continuam em
  **Detalhes**.
- **Valores abaixo de um centavo se leem bem dentro de uma frase**
  (#1075): acabou o *cerca de menos de US$ 0,01*, e um orçamento ou limite
  tão pequeno aparece como foi definido, como em *US$ 4,20 do orçamento de
  US$ 0,002*.
- **Palavras menores** (#1075): uma tarefa de um só clipe ou de uma só
  imagem não fala mais em *1 of 1 clips*; um rascunho em 480p leva 480p no
  nome, não o tamanho cheio do modelo; um clipe que falhou diz **Nenhum
  clipe novo**, porque a cena ainda pode ter um; e o movimento da câmera
  agora é **Movimento da câmera**, separado do **Movimento** da imagem.
- **O que é dito nunca deixa um ponto de interrogação sozinho na linha**
  (#1075): a última palavra vai com ele.
- **A imagem grande deixa espaço para a transcrição numa janela pequena**
  (#1075): ela cobria a transcrição e parte das abas.

## 0.9.0

### Clipes

- **A estimativa do vídeo conta os rascunhos e as finais** (#617): quando
  o canal faz primeiro rascunhos em 480p, a estimativa do vídeo inteiro
  em Produção e gastos conta cada clipe que falta como o rascunho mais a
  versão final, e um rascunho já feito, aguardando revisão ou ainda em
  produção, como a final que ele deve enquanto o modelo puder fazê-la.
  Clipes e o próximo passo da Visão geral dizem o preço dos rascunhos e
  quanto as finais vão acrescentar, e a linha de cada cena mostra o preço
  da final ao lado do rascunho, então um rascunho nunca aparece como o
  custo inteiro de um clipe.
- **Referências na API da Higgsfield e no Kling direto** (#619): dois
  modelos de clipe novos levam as referências da cena (os retratos do
  elenco, o produto, o lugar, os objetos) ao lado da imagem da cena como
  primeiro quadro: o **Kling O3 Reference** na API da Higgsfield e o
  **Kling 3.0 Omni** (720p ou 1080p) com uma chave do Kling, cada um com
  até sete imagens, os quadros contados entre elas. São escolhas novas; os
  modelos que você escolheu continuam como estavam e seguem sem
  referências, porque os provedores deles não documentam nenhuma.
- **Clipes do Seedance direto do BytePlus ModelArk** (#679): a chave do
  BytePlus ModelArk que as tomadas interpretadas usam agora faz clipes de
  cena também, com o **Seedance 2.5 Flash** (720p), o **Seedance 2.5**
  (1080p, com rascunhos em 480p que ele mesmo finaliza em até 14 dias) e
  o **Seedance 2.0** (1080p). Eles levam as referências da cena: o
  ModelArk aceita quadros ou referências, nunca os dois, então com
  referências a imagem da cena vai como a primeira delas (até 30 imagens
  no Seedance 2.5, 10 no Flash, 9 no 2.0), e um clipe que precisa começar
  ou terminar num quadro exato vai com os quadros e sem referências. Toda
  imagem vai dentro do pedido, então nada é posto no seu bucket. São
  escolhas novas, listadas depois das de todos os outros provedores; os
  modelos que você escolheu continuam seus.
- **Folhas de três vistas** (#680): uma pessoa do elenco com retrato pode
  ganhar uma **folha de três vistas** (frente, costas e um close do
  rosto), desenhada a partir do retrato e só quando você aperta
  **Desenhar folha** na pessoa, em Cenas, com o preço mostrado antes. A
  pessoa passa a ir com o clipe da cena como a folha no lugar do retrato,
  nos modelos que aceitam referências; as imagens das cenas continuam
  sendo desenhadas a partir do retrato. Um retrato ou uma descrição nova
  descarta a folha, e **Remover folha** volta ao retrato.
- **Mudar um guia de movimento no chat e corrigir um plano só** (#645):
  com um guia de movimento, **Ajustar com IA** em Clipes abre mesmo antes
  de a cena ter um clipe e pode oferecer **Mudar o guia de movimento**: o
  guia é escrito de novo a partir do atual e do seu pedido, conferido do
  mesmo jeito, desenhado pelo renderizador que o desenhou, e espera sua
  aprovação. Um guia de vários planos lista seus **Planos**; quando ele
  está aprovado e a cena tem um clipe final, **Corrigir este plano** faz
  um clipe só do tamanho desse plano, a partir do próprio quadro do clipe
  onde o plano começa e com esse plano do guia, e o emenda no clipe no
  lugar desse trecho. O clipe emendado espera sua revisão, e as notas
  dele registram o plano e o guia.
- **O painel do guia de movimento em Clipes se lê de uma vez** (#686): a
  folha de contato ocupa o formato da própria folha, sem faixas vazias
  acima e abaixo; o estado do guia (esperando sua aprovação, ou aprovado)
  é uma frase inteira que quebra de linha num painel estreito, onde antes
  era cortada; e em **Planos** cada **Corrigir este plano** fica no fim
  da sua linha, ao lado do plano quando os dois cabem e embaixo dele
  quando não cabem, com o motivo de um plano não poder ser corrigido
  logo abaixo desse plano.

### Produtos

- **Anúncios para um público que você descreve, sem canal** (#692): a
  aba Ângulos de um produto global agora pergunta **Para** quem: os
  canais do projeto aberto ou, em **Sem projeto**, públicos que você
  descreve com **Novo público…** (um nome, quem são, um idioma, um país
  e, se quiser, um narrador global). Os ângulos para um público leem o
  que ele diz no lugar do público de um canal e rodam com as chaves e o
  orçamento do próprio Bardo, sem projeto, mesmo com um projeto aberto.
  Aprovar um deles pergunta de qual canal vêm as configurações (ou os
  padrões de um canal novo) e começa um anúncio avulso de 30 segundos em
  **Sem projeto**, na etapa Briefing, com o idioma, o país e o narrador
  do público. Depois o ângulo diz onde está o vídeo: **Abrir o vídeo**
  ou **Aprovado · vídeo apagado**. Duplicar, trazer para um projeto ou
  compartilhar um produto deixa os públicos dele para trás.
- **Anúncios avulsos até os arquivos, e para dentro de um projeto**
  (#693): com **Sem projeto** aberto, Vídeos tem **Novo anúncio…** ao
  lado de Novo vídeo avulso: ele lista os produtos globais prontos para
  um anúncio e abre o escolhido na aba Ângulos de anúncio, no primeiro
  público ou em Novo público…. Um anúncio avulso passa por todas as
  etapas de anúncio, do roteiro do anúncio e da verificação das
  afirmações até o cartão final, e exporta uma pasta para cada rede com
  o lembrete de divulgação de cada uma, depois da revisão do anúncio,
  além das exportações para posicionamentos. **Mover para um projeto**
  agora aceita um anúncio avulso e mantém ele como anúncio, com briefing,
  afirmações e ângulo; o ângulo fica no público como **Movido para
  Projeto › Canal**, e avisa enquanto esse projeto está arquivado. Um
  pacote de projeto, e o que o Bardo guarda de um projeto excluído, leva
  o ângulo e o público de cada anúncio avulso movido, então o vídeo
  continua anúncio em outro computador; lá o público aparece só para
  leitura no produto, que virou do projeto.
- **O formulário do público abre onde você pediu** (#696): Novo
  público… e Editar o público abrem o formulário dentro de Propor
  ângulos, sob Para, no lugar da linha do público e dos botões da
  proposta, e trazem ele para a vista; enquanto um público novo é
  descrito, nada do que estava escolhido antes aparece. Editar e Apagar
  o público ficam no menu ⋯ da linha dele, o erro de um campo toma o
  lugar da dica, as listas de País e Narrador buscam no seu idioma
  (Idioma e Configurações de não precisam de caixa de busca), o canal ou
  público escolhido aparece como seleção em todos os temas em vez de um
  botão cinza, e o nome do projeto aberto aparece sobre os canais dele
  quando os públicos também aparecem.
- **Novo anúncio… lista os produtos em linhas, só na lista** (#698):
  Novo anúncio… mostra cada produto pronto numa linha com o tipo e
  quantos públicos ele tem (ou *Nenhum público ainda*), escolhida com um
  clique ou com as setas e Enter, e um nome longo termina em "…". Sem
  produto pronto, o cartão diz por quê e oferece **Abrir Produtos**. Novo
  vídeo avulso e Novo anúncio… ficam na lista de vídeos avulsos e não
  aparecem mais sobre um vídeo aberto; numa janela estreita Novo
  anúncio… é a primeira linha do menu ⋯, e o título da lista mantém o
  espaço dele. Os formulários sobre a lista ou um vídeo não ficam mais
  largos que o que está embaixo, a marca Anúncio divide a linha do
  formato nos cartões do Palco, e Mover para um projeto avisa que um
  anúncio avulso continua anúncio.
- **O arquivo de configurações leva a ficha de cada produto** (#314):
  junto com o briefing vão o texto da ficha, cada afirmação com a fonte e
  a situação dela, e as páginas lidas. Um produto que o arquivo adiciona
  chega com a ficha; num produto que ele substitui, a ficha do arquivo é
  somada à de lá do jeito que uma pesquisa soma, então nada do que existe
  muda e uma afirmação rejeitada lá continua rejeitada. Cada afirmação
  chega como saiu: confirmada continua confirmada, a que esperava continua
  esperando. Um produto cuja ficha está sendo preenchida aqui não é
  importado com a ficha do arquivo,
  e uma ficha que este Bardo não consegue ler é listada e fica de fora
  enquanto o briefing entra. Arquivos feitos antes continuam importando.

- **As fotos de produto seguem o tipo da imagem e a transparência real
  dela** (#320): marcar de novo a imagem de um produto como foto ou tela
  agora deixa as imagens do anúncio que a mostram como **A compor**, o
  cartão final também, e compor de novo, o que é grátis, apresenta a
  imagem do jeito novo (uma tela dentro de um aparelho, uma foto como
  cartão ou recortada). E uma foto só é **Recortada** quando pelo menos
  um pixel dela é transparente: o Bardo lê os pixels uma vez, quando a
  imagem entra, então uma foto salva com canal alfa e sem nada
  transparente só recebe o cartão. As imagens que você já tem são lidas
  uma vez na primeira vez que esta versão abre, e as imagens de anúncio
  compostas antes dela ficam como **A compor** uma vez: componha de novo
  antes de renderizar, porque o vídeo espera por um cartão final
  desatualizado.

### Tarefas

- **Uma tarefa que terminou não roda de novo** (#202): uma tarefa cujo
  trabalho foi feito (um envio, uma geração paga) agora fica salva como
  concluída mesmo quando o Bardo perdeu o controle dela por um momento,
  por exemplo com o banco de dados ocupado ou o computador em suspensão,
  ou quando você fechou o Bardo bem quando ela terminava. Antes, essa
  tarefa rodava uma segunda vez, o que podia enviar ou pagar pela mesma
  coisa duas vezes. Uma tarefa parada no meio continua de onde parou, e
  uma tarefa que o agente em segundo plano assumiu fica com o agente.

### Projetos

- **Uma pasta nova para um projeto cuja pasta se perdeu de vez** (#348):
  quando a pasta de um projeto não é encontrada, o seletor e a Visão
  geral agora oferecem **Criar uma pasta nova aqui…** ao lado de
  **Localizar…**. Ele pergunta onde e dá ao projeto uma pasta nova,
  vazia: as tarefas dele voltam a rodar, e o que os vídeos guardavam na
  pasta antiga é feito de novo quando você pedir. Se a pasta antiga
  voltar depois, **Localizar…** ainda aceita ela.
- **Um disco desconectado durante uma tarefa não perde nada** (#348):
  uma tarefa de cenas que encontra um retrato faltando porque a pasta do
  projeto sumiu enquanto ela rodava agora mantém o retrato, não marca
  nenhuma cena como falha e não paga nada. A tarefa espera em Tarefas e
  continua sozinha quando a pasta volta.
- **Uma pasta de rede lenta nunca trava o Bardo** (#348): as pastas dos
  projetos são lidas em segundo plano, cada uma com no máximo três
  segundos, e uma pasta que não responde conta como não encontrada.
  Abrir o seletor ou digitar o nome de um projeto novo não lê mais o
  disco na thread da janela.
- **As tarefas acompanham um canal movido** (#348): uma tarefa repetida
  depois que o canal dela foi para outro projeto espera a pasta desse
  projeto, não a do antigo. Um canal movido enquanto a mídia está sendo
  movida ganha uma mudança própria, logo em seguida.

### Quem faz o trabalho de IA

- **O seu plano do ChatGPT pode pagar os textos da OpenAI** (#590): a
  rota construída na 0.7.0 agora está ligada. Em Configurações › Chaves
  de API, em **Planos com login**, o cartão **plano do ChatGPT** faz
  login pelo **Entrar com o ChatGPT** da própria OpenAI, no seu
  navegador, e **Rota da OpenAI** escolhe se os textos da OpenAI são
  pagos pela sua chave da OpenAI (o padrão) ou pelo plano, com as mesmas
  duas trocas da rota do Claude, as duas desligadas. A OpenAI agora abre
  o uso do plano a projetos pessoais que rodam no computador, como o
  Bardo. Imagens e pesquisa pela OpenAI continuam na chave. A página
  *Usar o seu plano do ChatGPT* do guia e o tour das Configurações
  explicam. A política de privacidade (versão 23) diz o que o login e
  as conferências dele enviam à OpenAI; o Bardo pede que você a aceite
  de novo antes de usar o YouTube.
- **A lista de modelos do plano é lida como a OpenAI documenta**
  (#590): a conferência do cartão fica com os modelos que a OpenAI lista
  para exibição, então um plano de verdade não falha mais nela por uma
  resposta no formato documentado.

### Privacidade

- **A política de privacidade está na versão 23**: agora ela diz o que o
  login do plano do ChatGPT e as conferências dele enviam à OpenAI (#590).
  Depois de atualizar, aceite a política de novo em Configurações › Sobre
  antes de o Bardo usar o YouTube; até lá, os envios agendados para o
  YouTube que o próprio Bardo publica param e pedem o aceite, e as
  métricas do YouTube não são lidas. Vídeos já agendados no próprio
  YouTube saem como planejado.

### Atualizando da 0.8.0

O banco de dados se atualiza sozinho na primeira abertura; projetos,
estilos, chaves, produtos e conexões continuam. O texto da OpenAI segue
na sua chave até você entrar com um plano do ChatGPT e escolhê-lo como
rota. Aceite a política de privacidade de novo em Configurações › Sobre
antes de o Bardo usar o YouTube.

## 0.8.0

### Pesquisa

- **Pistas dos índices gratuitos do Firecrawl antes de cada passada da
  pesquisa** (#672): salve uma chave do Firecrawl em Configurações ›
  Chaves de API (o plano gratuito basta, e **Testar chave** é uma consulta
  gratuita que não envia nada seu) e a pesquisa de um dossiê passa a
  consultar o foco de cada passada em dois índices de fontes primárias:
  artigos científicos e publicações do governo dos EUA. Cada índice dá à
  passada até cinco pistas, citadas como material que ela pode abrir,
  citar ou ignorar; só uma pista citada nas notas da passada conta entre
  as páginas que a execução leu, e toda entrada continua esperando por
  você. Configurações › Dossiê tem uma opção por índice, as duas ligadas
  assim que a chave é salva. As consultas são gratuitas e nunca aparecem
  em Custos, uma consulta que falha nunca derruba a execução, e cada
  execução na aba Pesquisa diz o que cada passada consultou e quantas
  pistas recebeu. Uma consulta envia ao Firecrawl uma linha: a sua
  instrução ou a pergunta do dossiê, com o título e o ângulo do vídeo
  (política de privacidade, versão 22). Sem uma chave do Firecrawl nada
  muda.
- **O que é uma pista** (#671): os índices são o Research Index de
  artigos científicos do Firecrawl e o Government Index de leis,
  regulamentos, decisões judiciais e publicações de órgãos do governo dos
  EUA, consultados com a sua própria chave do Firecrawl. As consultas não
  gastam créditos do Firecrawl em nenhum plano; só ficam os artigos que o
  índice pontua como plausíveis e só páginas `https`, e um PDF fica como
  pista sem o endereço.

### Privacidade

- **A política de privacidade está na versão 22**: agora ela diz o que
  vai para o Firecrawl quando a pesquisa de um dossiê consulta os índices
  dele numa passada. Depois de atualizar, aceite a política de novo em
  Configurações › Sobre antes de o Bardo usar o YouTube; até lá, os envios
  agendados para o YouTube que o próprio Bardo publica param e pedem o
  aceite, e as métricas do YouTube não são lidas. Vídeos já agendados no
  próprio YouTube saem como planejado.

### Atualizando da 0.7.0

O banco de dados se atualiza sozinho na primeira abertura; projetos,
estilos, chaves e conexões continuam. A pesquisa funciona como antes até
você salvar uma chave do Firecrawl. Aceite a política de privacidade de
novo em Configurações › Sobre antes de o Bardo usar o YouTube.

## 0.7.0

### Quem faz o trabalho de IA

- **OpenAI ou Gemini podem escrever o texto** (#570): **Texto**, em *Quem
  faz o trabalho de IA* em Configurações › Chaves de API, escolhe quem
  escreve cada tarefa de texto (ideias, roteiros, planos de cenas, prompts,
  títulos, o chat da cena e o Pergunte ao Bardo): Claude (o padrão), OpenAI
  com a sua chave da OpenAI, ou Gemini. **Modelo principal** escolhe o
  modelo com que a OpenAI ou o Gemini escrevem. **Pesquisa na web**
  escolhe quem pesquisa dossiês e produtos: Claude (o padrão) ou a OpenAI
  com a busca na web dela. Um provedor cuja chave não foi salva não pode
  ser escolhido e diz qual chave falta. A chave da OpenAI tem o seu cartão,
  a configuração passo a passo e a verificação em Configurações › Chaves de
  API. Estimativas, orçamentos e Custos dizem o provedor e o modelo que
  responderam. Uma tarefa em andamento quando a escolha muda falha na
  próxima requisição sem enviar nada, então nenhuma tarefa fica dividida
  entre dois provedores. O Bardo nunca manda sozinho uma requisição que
  falhou para outro provedor.
- **O seu plano Google AI para o texto do Gemini** (#577, #578): **Plano
  Google AI**, em *Planos com login*, encontra e verifica a sua linha de
  comando do Antigravity, instalada e com login, depois que você lê e
  marca o que dizem os termos do Google. Enquanto o Gemini escreve, a
  **Rota do Google** escolhe a chave do Gemini (o padrão) ou o plano, e
  **Quando uma rota não puder pagar** diz se uma requisição que o plano
  recusa passa para a chave. O plano roda com todas as ferramentas
  negadas; imagens e um modelo que o plano não lista vão sempre para a
  chave, com o preço mostrado antes.
- **Narração com vozes do Google** (#575): *Escolher uma voz*, num
  narrador, lista as trinta vozes prontas do Gemini ao lado das suas vozes
  da ElevenLabs, agrupadas por provedor. Uma voz do Google é lida pelo
  Gemini 3.8 Flash TTS com a sua chave do Gemini e ouvida de volta pelo
  Gemini Transcribe para marcar o tempo das palavras nas legendas; as duas
  chamadas têm preço e ficam registradas em Custos. Vozes clonadas, troca
  de voz, limpeza e marcação de tempo de uma gravação continuam com a
  ElevenLabs.
- **Análise de vídeo pela OpenAI** (#588): **Análise de vídeo** escolhe
  quem analisa os arquivos de vídeo de onde um estilo aprendido é
  aprendido: Google (o padrão) ou OpenAI. Com a OpenAI o arquivo nunca sai
  deste computador: o modelo pede ao Bardo quadros, um recorte da imagem
  ou um trecho do som, em poucas rodadas e dentro de um limite que o Bardo
  controla, e então responde. A estimativa é o máximo que essas rodadas
  podem custar (cerca de US$ 5 para um trecho de 10 minutos); **Tentar de
  novo** continua da última rodada respondida. Links do YouTube são sempre
  analisados pelo Google.
- A falha de créditos da OpenAI esgotados não oferece mais uma rota de
  plano que esta versão não tem (#613).

### Música e transcrição

- **Música pelo Lyria** (#574): ao lado de **Gerar música**, escolha quem
  compõe, cada um com o que custa uma faixa: ElevenLabs Music (o padrão)
  ou o Lyria do Google com a sua chave do Gemini, a US$ 0,08 a faixa. O
  Lyria faz músicas de até uns três minutos, então é oferecido para
  narrações de três minutos ou menos, e aparece acinzentado com esse
  motivo acima. Uma faixa do Lyria que volta mais curta que o vídeo ou que
  pode ter canto fica para revisão com uma marca (ela já foi paga); uma
  que pode ter canto só pode ser usada depois que você a ouvir. Uma faixa
  mais longa que o corte termina com o corte, em fade out.
- **Escolha quem transcreve** (#574): **Transcrição**, em *Quem faz o
  trabalho de IA* em Configurações › Chaves de API, escolhe quem escreve o
  que uma captura diz, para conferir se segue o roteiro: ElevenLabs (o
  padrão) ou o Gemini Transcribe do Google com a sua chave do Gemini. A
  voz da captura continua com a ElevenLabs. A política de privacidade diz
  o que vai para o Google em cada caso.

### Aparência

- **Valores na fonte do texto** (#644): a Bancada desenha preços, tempos
  e contagens em Geist com algarismos de largura igual, onde usava Geist
  Mono, então *US$ 47,25* não tem mais um espaço de cada lado da vírgula e
  uma linha como *cerca de US$ 0,01* fica numa fonte só; colunas de números
  continuam alinhadas. Um tema de alto contraste desenha os números na
  fonte do Windows, como o texto. Só os temas de terminal, monoespaçados
  por inteiro, mantêm uma fonte monoespaçada.
- **A lista de vídeos mostra os títulos** (#640): na Bancada, a coluna
  *Vídeo* da tabela ocupa o espaço que as outras duas deixam, então um
  título aparece inteiro (em duas linhas quando uma não basta) e a linha
  abaixo dele reduz o formato a uma palavra (*Short*) antes de ser
  cortada; a coluna *Próximo passo* diz só o passo. Um vídeo publicado não
  mostra a linha de etapas: diz *Publicado* e o dia em que a primeira
  publicação foi ao ar. No Palco, os cartões de uma fileira dividem a
  largura dela (três numa janela de 1000 px), e um vídeo ainda sem imagem
  mostra o formato na cor do projeto com a primeira letra do título.
- **Números em grade** (#641): os números de resumo das etapas *Render* e
  *Publicação* e de *Desempenho* (e de Custos) ficam dois a dois ao lado
  de uma lista e quatro lado a lado onde a tela é larga, onde antes
  ficavam empilhados um por linha; as ações da etapa aparecem sem rolar
  numa janela de 1000 × 700. Um número dito em palavras (*Ligado*, *Pelo
  Claude*) usa o tamanho de um título de cartão, não o de um número, e um
  número desce um tamanho quando o cartão não o comporta inteiro (os
  números do Palco são os maiores). Nas linhas estreitas de vídeos do
  Caderno, *Abrir* e *Continuar* desenhados como ícone mostram uma seta,
  não mais um sinal de mais (#652).
- **Templates em lista** (#642): os tipos de template são uma lista, uma
  linha por tipo, sob dois títulos, *Para vídeos* e *Para anúncios*, e o
  tipo mostrado é a linha selecionada, onde antes eram uma nuvem de botões
  cujo selecionado parecia desativado. As versões ficam listadas sob o
  nome do template, e *Importar de outro projeto* e *Abrir arquivo de
  item…* ficam no menu **⋯** dele. *Tornar próprio deste projeto* perde o
  ícone quando o detalhe é estreito.
- **Definir orçamento numa janela estreita** (#653): em Custos ›
  Orçamentos, um provedor sem orçamento dá a *Definir orçamento* o espaço
  que tem: as palavras saem primeiro, depois o botão vira um **+**; ele
  não é mais desenhado por cima da coluna *Gasto*.
- **Palavras e linhas com pontos ficam inteiras** (#638): uma linha de
  informações separadas por *·* quebra entre os itens, nunca no meio de
  um, e nunca começa nem termina com o ponto; nomes de redes mantêm as
  palavras inteiras, e a contagem de canais da barra de título aparece
  inteira ou não aparece.
- **Linhas ficam dentro dos cartões** (#636): em Custos (chamadas sem
  preço, Orçamentos), Contas, Vídeos, Produtos, Pesquisa e Tarefas, linhas
  que passavam do cartão agora quebram ou cedem espaço; as colunas de
  Orçamentos são medidas pelo conteúdo e o indicador de estado fica sob a
  barra de uso.
- **A ação principal de uma barra de ferramentas nunca é cortada** (#637):
  quando as outras ações já viraram ícones e a barra ainda não cabe, ela
  ganha uma segunda linha; no Palco, a barra de ferramentas ganha uma
  linha própria sob a faixa de etapas.
- **Cabeçalhos e faixa de etapas** (#639, #660): a etapa em que você está
  mantém o nome na faixa; os nomes das etapas aparecem inteiros ou só o
  da atual, nunca cortados; no cabeçalho de um vídeo, as informações saem
  antes de o título encurtar, e na janela mais estreita o caminho de volta
  é só a seta.
- **Pequenos alinhamentos** (#643, #659, #661, #662): as dicas em *Quem
  faz o trabalho de IA* têm uma ou duas linhas com *Mais no guia*; os
  cartões de estilo da interface dividem a fileira; os números de resumo
  mantêm duas colunas até 640 px; a linha de estado dos vídeos no Caderno
  quebra por itens inteiros e as linhas da visão de leitura têm o mesmo
  recuo da cena aberta; o indicador de predefinição de uma conta ganha
  linha própria em 640 px; as palavras da narração perdem um espaço
  duplo; o título Voz em Narradores não aparece mais repetido.
- **Desempenho diz *todas sincronizadas*** (#658) quando todas as
  publicações estão sincronizadas, onde antes repetia a contagem
  (*4 4 sincronizadas*).

### Imagens

- **Escolha o modelo de imagem** (#573): **Modelo de imagem**, em *Quem
  faz o trabalho de IA* em Configurações › Chaves de API, escolhe o modelo
  que desenha todas as imagens: Nano Banana 2 (o padrão), Nano Banana 3 ou
  Pro com a sua chave do Gemini, ou o GPT Image da OpenAI em qualidade
  padrão ou fina com a sua chave da OpenAI. O menu mostra quanto custa uma
  imagem com cada um; um modelo cuja chave não foi salva diz qual chave
  falta. Um canal pode escolher o seu, ao lado do modelo de vídeo. Uma
  tarefa de imagem nunca troca de modelo sozinha, e Custos e os detalhes
  de cada imagem dizem o modelo que a desenhou.

### Clipes

- **Primeiro um rascunho em 480p** (#604): **Clipes das cenas**, num
  canal, pode fazer o clipe de cada cena como um rascunho barato em 480p
  nos modelos que têm esse nível (Seedance 2.0 e 2.5 no plano da
  Higgsfield). O rascunho toca no corte marcado como **Rascunho**; **Fazer
  o final**, com o preço no botão, termina o rascunho em 1080p (Seedance
  2.5, em até sete dias) ou amplia os próprios quadros dele (Seedance 2.0),
  sem nunca gerar o clipe de novo. **Em resolução final** faz um clipe
  completo novo. Custos lista rascunhos e finais separados. Um rascunho não
  pode ser editado com IA até o final dele ser feito (#633).
- **O clipe vê as referências da cena** (#605): as imagens com que a
  imagem de uma cena foi desenhada (os retratos do elenco, o produto, o
  lugar e os objetos recorrentes) vão junto com o clipe nos modelos que
  aceitam imagens de referência, cada uma com a sua função no prompt;
  **Referências**, ao lado do clipe, lista o que foi e o que ficou de fora.
  Novos no plano da Higgsfield: **Seedance 2.0 Mini** e **Happy Wan**.
- **A câmera da cena** (#605): **Câmera**, em Movimento numa cena, diz
  como ela é filmada (**Posição**, **Lente**, **Movimento**, **O que o
  espectador entende**). O plano de cenas preenche e todo prompt de clipe
  leva a câmera.
- **Vídeos de controle que o ModelArk não lê** (#223): o vídeo de
  controle de uma captura fora do que o Seedance 2.5 no BytePlus ModelArk
  lê (taxa de quadros, lados, pixels, proporção) é recusado com o motivo
  antes de qualquer envio ou cobrança.

### Guias de movimento

- **Um guia de movimento para a cena** (#608, #622, #623, #625): na etapa
  Clipes, **Criar guia de movimento** pede ao modelo de texto uma animação
  curta, cinza, de formas simples, que mostra ao modelo de vídeo a câmera,
  a lente, o enquadramento e o ritmo do clipe. O Bardo desenha o guia
  neste computador, sem custo, e mostra a folha de contato e o que
  desenhou; o modelo de texto confere a folha uma vez. **Aprovar guia**
  manda o guia com os clipes da cena como o primeiro vídeo de referência,
  nos modelos que aceitam vídeos de referência (Seedance 2.0, 2.0 Mini,
  2.5 e Happy Wan no plano da Higgsfield). Escrever e conferir custam o
  mesmo que duas requisições de texto.
- **Configurações › Guias de movimento** (#624): ligue ou desligue cada
  renderizador (a versão em Rust, na placa de vídeo ou no processador; o
  motor em C++, só 1920 × 1080) e escolha o padrão, ou **Perguntar toda
  vez**. Um renderizador que falta nesta cópia diz isso e nunca é trocado
  por outro.

### Privacidade

- **A política de privacidade está na versão 21**: agora ela diz o que
  vai para a OpenAI quando ela escreve, pesquisa ou analisa arquivos de
  vídeo (os quadros e o som que pede, nunca o arquivo), para o Google no
  texto do Gemini, nas vozes, na transcrição e na música do Lyria, e o que
  a linha de comando do seu plano Google AI recebe. Depois de atualizar,
  aceite a política de novo em Configurações › Sobre antes de o Bardo usar
  o YouTube; até lá, os envios agendados para o YouTube que o próprio
  Bardo publica param e pedem o aceite, e as métricas do YouTube não são
  lidas. Vídeos já agendados no próprio YouTube saem como planejado.

### Por dentro

- O Bardo volta a ser compilado com o Rust estável, com o ONNX Runtime
  1.31 para os modelos de visão locais (#257).

### Atualizando da 0.6.0

O banco de dados se atualiza sozinho na primeira abertura; projetos,
estilos, chaves e conexões continuam. Nada muda até você escolher outro
provedor: o Claude continua escrevendo, a ElevenLabs continua narrando e
transcrevendo, o Google continua analisando arquivos de vídeo, e os clipes
são feitos em resolução completa. Aceite a política de privacidade de novo
em Configurações › Sobre antes de o Bardo usar o YouTube.
