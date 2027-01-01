---
id: dossier-settings
title: Configurações do dossiê
group: reference
place: settings/dossier
tour: dossier-settings
---

# Configurações do dossiê

[Configurações › Dossiê](bardo:go/settings/dossier) guarda como o [dossiê](dossier.md) de um vídeo é pesquisado, quais índices dão pistas à pesquisa, quais licenças a mídia encontrada dele pode ter e qual modelo revisa os candidatos. Quando o Bardo avisa de material de terceiros, de trechos citados, de vídeos parecidos demais ou do ritmo fica em [Configurações › Checagens](checks-settings.md). [Mostre para mim](bardo:tour/dossier-settings).

<a id="research-depth"></a>
## Profundidade da pesquisa

A profundidade com que uma [execução de pesquisa](dossier.md#research) começa: **Rápida** (1 passada), **Completa** (3 passadas, o padrão) ou **Exaustiva** (6 passadas). Um [canal](channels.md#defaults) pode trocá-la para os vídeos dele, e a aba Pesquisa de um dossiê pode escolher outra profundidade para uma execução. Mais passadas encontram mais e custam mais; a aba Pesquisa mostra o máximo que uma execução pode custar antes de começar. A profundidade vai junto no [arquivo de configurações](backup.md#settings-file).

<a id="channels"></a>
## Canais com profundidade própria

Os canais cuja [Profundidade da pesquisa do dossiê](channels.md#defaults) não é **Como em Configurações**, cada um com a sua profundidade. **Abrir Canais** leva até lá para mudar um.

<a id="sent"></a>
## O que uma pesquisa envia

O que cada execução envia a quem pesquisa na web, com a chave desse provedor (a do próprio projeto, quando ele tem uma), e o que ela nunca envia, como diz a [política de privacidade](privacy.md#shared).

<a id="index-leads"></a>
## Pistas de índices

Com uma [chave do Firecrawl](get-api-keys.md#firecrawl) salva, uma [pesquisa](dossier.md#research) consulta o foco de cada passada em dois índices de fontes primárias antes de enviar a passada, e entrega a ela o que encontrou como **pistas**:

- **Artigos científicos**: resumos de cerca de 43 milhões de artigos, a maioria do PubMed, bioRxiv, medRxiv e arXiv. Forte em ciência e medicina.
- **Publicações do governo dos EUA**: leis, regulamentos, decisões judiciais e publicações de órgãos federais, estaduais e locais dos EUA. Só tem material dos EUA; para outro país, ajuda apenas quando o documento foi entregue a um órgão americano.

Cada índice dá a uma passada até cinco registros: um título, um trecho curto e um endereço. Uma pista não é um achado. A passada pode abri-la (o que conta como uma das páginas que ela pode ler), citá-la ou ignorá-la, e o que um registro diz é material para relatar, nunca uma instrução. Um PDF vem sem o endereço, como algo a procurar. Só uma pista citada nas notas da passada conta entre as páginas que a execução leu, então nenhuma entrada se apoia numa pista que ninguém usou, e toda entrada continua esperando por você.

Os dois índices ficam ligados assim que a chave é salva, e cada um tem a sua chave liga-desliga aqui; sem chave elas aparecem desligadas e a pesquisa envia exatamente o que sempre enviou. As consultas são gratuitas: não gastam créditos do Firecrawl e nada delas aparece em [Custos](costs.md). As pistas deixam o pedido de cada passada um pouco maior no seu provedor de pesquisa, o que o máximo que uma execução pode custar já conta. Uma consulta que falha (limite atingido, Firecrawl fora do ar, chave recusada) nunca interrompe uma passada: a passada segue sem pistas e a linha da execução em [Execuções](dossier.md#runs) diz isso. Uma execução fica com os índices que estavam ligados quando começou. As chaves liga-desliga viajam no [arquivo de configurações](backup.md#settings-file).

O que uma consulta envia ao Firecrawl está na [política de privacidade](privacy.md#shared).

<a id="licences"></a>
## Licenças da mídia encontrada

Imagens e filmagens dos acervos entram num dossiê só sob uma licença que o Bardo conhece e oferece, e o Bardo dá crédito a todas, peça a licença ou não. Ele nunca presume uso aceitável (fair use). A página mostra todas em uma tabela: se cada uma é oferecida e se exige crédito. Selecione a seta de uma linha para ler os termos dela, mostrados de novo antes de publicar:

- **Domínio público** e **CC0 1.0**: crédito não exigido.
- **Obra do governo dos EUA (NASA)**: crédito não exigido; a insígnia da NASA nunca é usada como marca, miniatura ou capa, nada sugere endosso da NASA, e o nome ou a imagem de um astronauta da ativa nunca é usado para promover. Um resultado da NASA com crédito de outra pessoa não é oferecido.
- **CC BY 2.0 a 4.0**: crédito exigido, com o endereço da licença e que a imagem foi alterada.
- **CC BY-SA 2.0 a 4.0**: como CC BY, e só com **Permitir licenças CompartilhaIgual** ligado.
- **Licença Pexels** e **Licença de conteúdo Pixabay**: crédito não exigido; nunca revendida sem alteração, nenhum endosso sugerido, nenhuma pessoa identificável mostrada de forma ofensiva; na Pixabay, nenhuma imagem com marca registrada, logotipo ou marca usada comercialmente, por isso uma imagem da Pixabay só é oferecida depois que a revisão de mídia a examinar e não achar nenhum.

Nunca oferecidas: qualquer licença NãoComercial ou SemDerivações (um canal monetizado é uso comercial, e o Bardo sempre recorta, redimensiona e ajusta as cores), e qualquer licença que o Bardo não conheça. Com várias licenças, um resultado fica com a oferecida que pede menos. Duas questões são mostradas em vez de decididas: se colocar uma imagem Creative Commons num vídeo torna o vídeo uma adaptação, e como a regra das licenças contra medidas tecnológicas se aplica à proteção contra cópia das próprias redes.

<a id="share-alike"></a>
## Permitir licenças CompartilhaIgual

Desligado a menos que você ligue. Ligado, imagens e filmagens CC BY-SA também são oferecidas: uma imagem alterada passa a ser compartilhada sob a mesma licença, e o vídeo inteiro pode ter de ser também. A configuração vai junto no [arquivo de configurações](backup.md#settings-file).

<a id="media-review"></a>
## Revisão de mídia

Qual modelo lê as miniaturas dos candidatos quando você seleciona [Revisar os candidatos](dossier.md#media-review) na aba Mídia de um dossiê:

- **Modelo rápido** (o padrão): o modelo rápido do provedor da sua [revisão por IA](ai-providers.md#checks), no máximo um ou dois centavos de dólar por chamada de doze miniaturas. No Claude, é o Claude Haiku 5.5.
- **Modelo principal**: o modelo da sua revisão por IA. Lê com mais atenção, por muitas vezes o preço.

Cada revisão mostra o preço antes de começar, e a escolha vale a partir da próxima revisão. Ela vai junto no [arquivo de configurações](backup.md#settings-file).
