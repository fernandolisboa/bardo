---
id: dossier-settings
title: Configurações do dossiê
group: reference
place: settings/dossier
tour: dossier-settings
---

# Configurações do dossiê

[Configurações › Dossiê](bardo:go/settings/dossier) guarda como o [dossiê](dossier.md) de um vídeo é pesquisado, quais licenças a mídia encontrada dele pode ter e qual modelo revisa os candidatos. [Mostre a aba](bardo:tour/dossier-settings).

<a id="research-depth"></a>
## Profundidade da pesquisa

A profundidade com que uma [execução de pesquisa](dossier.md#research) começa: **Rápida** (1 passada), **Completa** (3 passadas, o padrão) ou **Exaustiva** (6 passadas). Um [canal](channels.md#defaults) pode trocá-la para os vídeos dele, e a aba Pesquisa de um dossiê pode escolher outra profundidade para uma execução. Mais passadas encontram mais e custam mais; a aba Pesquisa mostra o máximo que uma execução pode custar antes de começar. A profundidade vai junto no [arquivo de configurações](backup.md#settings-file).

<a id="channels"></a>
## Canais com profundidade própria

Os canais cuja [Profundidade da pesquisa do dossiê](channels.md#defaults) não é **Como em Configurações**, cada um com a sua profundidade. **Abrir Canais** leva até lá para mudar um.

<a id="sent"></a>
## O que uma pesquisa envia

O que cada execução envia ao Claude, da Anthropic, com a chave do Claude (a do próprio projeto, quando ele tem uma), e o que ela nunca envia, como diz a [política de privacidade](privacy.md#shared).

<a id="licences"></a>
## Licenças da mídia encontrada

Imagens e filmagens dos acervos entram num dossiê só sob uma licença que o Bardo conhece e oferece, e o Bardo dá crédito a todas, peça a licença ou não. Ele nunca presume uso aceitável (fair use). A aba lista cada licença com o que ela pede e as condições dela, mostradas de novo antes de publicar:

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

- **Modelo rápido** (o padrão): Claude Haiku 5.5, menos de um centavo de dólar por chamada de doze miniaturas.
- **Modelo principal**: o modelo com que o Bardo escreve todo o resto. Lê com mais atenção, por cerca de quarenta vezes o preço.

Cada revisão mostra o preço antes de começar, e a escolha vale a partir da próxima revisão. Ela vai junto no [arquivo de configurações](backup.md#settings-file).

<a id="reuse-threshold"></a>
## Aviso de reúso

**Aviso de reúso acima de** define a parte de material de terceiros num corte (mídia encontrada, clipes feitos a partir dela e importações declaradas que não são suas) acima da qual a Edição e as revisões do render, do envio e da exportação mostram um [aviso](editor.md#reuse), de 10% a 90% em passos de 5. 40% é a regra prática do Bardo, não um número de alguma rede, e o aviso nunca bloqueia. A escolha vai junto no [arquivo de configurações](backup.md#settings-file).
