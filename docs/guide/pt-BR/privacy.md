---
id: privacy
title: Política de privacidade
group: reference
---

# Política de privacidade

O Bardo é um app de desktop que roda no seu próprio computador. Não existe servidor do Bardo nem conta do Bardo: quem faz o Bardo não recebe nada sobre você, seus canais ou seus vídeos. Esta política diz o que o Bardo lê, guarda e envia, e como você apaga isso. O Bardo pede que você a aceite antes de usar o YouTube; [Configurações › Sobre](about.md#privacy) mostra se você aceitou e traz um link para cá.

<a id="youtube"></a>
## Serviços de API do YouTube

O Bardo usa os **Serviços de API do YouTube** para enviar e agendar seus vídeos, mostrar qual canal está conectado, ler os números dos seus posts e pesquisar nichos. Ao usar os recursos de YouTube do Bardo, você concorda em seguir os [Termos de Serviço do YouTube](https://www.youtube.com/t/terms). O que o Google faz com os dados que ele guarda está na [Política de Privacidade do Google](https://www.google.com/policies/privacy).

<a id="read"></a>
## O que o Bardo lê

Do YouTube, com a sua própria chave de API ou a autorização do seu canal:

- o id e o título do canal conectado;
- o status de processamento e de privacidade e o horário de publicação dos seus envios;
- os números públicos dos seus posts (visualizações, curtidas, comentários) e, num canal conectado, os números de dono do YouTube Analytics: visualizações engajadas, tempo assistido, visualização média, a curva de retenção do público e, num canal do Programa de Parcerias do YouTube, receita estimada e CPM;
- na pesquisa de nichos: vídeos públicos recentes de um mercado (ids, datas de publicação e visualizações) e o número de inscritos dos canais deles.

De você: o que você digita no Bardo (canais, roteiros, metadados), a mídia que você importa ou gera, e as suas chaves de API e credenciais de app.

O Bardo não lê comentários, mensagens, a identidade de inscritos nem dados privados de outros canais, e nada sobre quem assiste aos seus vídeos além dos totais acima.

<a id="use"></a>
## Como o Bardo usa esses dados

Só para fazer o que você pede no app: enviar e agendar seus vídeos, mostrar como seus posts vão em Desempenho, ranquear suas ideias de tema, mostrar a pesquisa de nichos e responder as perguntas que você faz ao Bardo sobre como usá-lo. O Bardo não tem anúncios, não vende nada e não monta perfil seu.

<a id="kept"></a>
## Onde fica guardado, e por quanto tempo

Tudo fica no seu computador, na sua conta do Windows ([Onde ficam seus dados e chaves](data-and-keys.md)): chaves de API, credenciais de app e tokens de login no Gerenciador de Credenciais do Windows, e o resto no banco de dados local do Bardo.

Dados do YouTube ficam guardados no máximo 30 dias, com uma exceção: os números do seu próprio canal conectado ficam enquanto o Bardo tiver a autorização desse canal e a tiver confirmado nos últimos 30 dias. Na prática:

- Os resultados da pesquisa de nichos e os ranqueamentos de tema feitos com eles são apagados 30 dias depois de lidos.
- Os números dos seus posts lidos com a chave de API são apagados 30 dias depois de lidos. Os posts de um canal conectado são lidos pela autorização do canal, então o histórico deles fica enquanto ele estiver conectado.
- Uma vez por dia, o Bardo confirma com o Google a autorização de cada canal conectado. Uma conexão que não pode ser confirmada por 30 dias é removida, com tudo o que foi lido por ela.
- Um post que o YouTube deixa de mostrar por 30 dias perde os números.
- Ao abrir, o Bardo lê de novo os números dos seus posts antes de eles completarem 30 dias, seja qual for a opção **Sincronizar ao abrir**, para que sejam atualizados em vez de perdidos.

Os backups deixam de fora os dados que expiram (pesquisa, ranqueamentos e números lidos com a chave); restaurado, a regra dos 30 dias vale de novo na hora ([Backup e restauração](backup.md)). O que é seu fica enquanto você quiser: seus canais, projetos, o link de cada post e o que o Bardo enviou.

<a id="shared"></a>
## O que é enviado, e para quem

O Bardo só envia dados aos serviços que você configurou, com as suas próprias chaves, para fazer o que você pede:

- **YouTube** (Google): seus vídeos e metadados quando você envia, e os pedidos acima.
- **Os provedores de IA que você usa**: o Claude, da Anthropic, escreve ideias de tema e roteiros, e o JEV, da TypeSafe, ranqueia ideias. Para isso, o Bardo manda para eles os dados do seu canal e alguns números calculados a partir de dados do YouTube: as notas de concorrência e tendência de um nicho, a mediana de visualizações por dia e o volume de envios, e as visualizações da primeira semana dos vídeos anteriores do seu canal. Nenhum vídeo, título, comentário ou canal lido do YouTube é enviado.
- **Quem faz o trabalho de IA** (a OpenAI, ou o Gemini, do Google, no lugar do Claude, da Anthropic): quando você escolhe OpenAI ou Gemini para os textos em [Quem faz o trabalho de IA](ai-providers.md), tudo o que esta política diz que vai para o Claude para escrever textos (ideias, roteiros, planos de cena, prompts, conferências, as perguntas do Pergunte ao Bardo) vai para esse provedor, com a chave dele, e nada disso vai para o Claude. Quando você escolhe a OpenAI para a pesquisa na web, o que a pesquisa de um dossiê ou de uma ficha de produto envia vai para a OpenAI, que pesquisa na web e lê páginas sob a política dela. Quando você escolhe um dos modelos de imagem da OpenAI, para todas as imagens ou para as de um canal, o que é enviado para desenhar uma imagem (o prompt dela e as imagens de referência de que ela parte: a primeira imagem do vídeo, retratos do elenco, imagens dos produtos) vai para a OpenAI no lugar do Gemini, do Google. O Bardo pede que a OpenAI não guarde as requisições de texto e de pesquisa (`store: false`); o que cada provedor faz com os dados que recebe é coberto pela política dele. Uma escolha que você muda vale a partir da próxima requisição; nada que já foi enviado é enviado de novo a outro lugar.
- **Transcrição, música e narração pelo Google** (a API do Gemini, do Google, no lugar da ElevenLabs): quando você escolhe Google em [Transcrição](ai-providers.md#transcription), o som de uma captura que você importa (só o som da gravação, nunca a imagem) vai para o Gemini Transcribe, que escreve as palavras e os tempos delas, no lugar da ElevenLabs; um som longo é enviado à Files API do Google para o pedido e apagado logo depois. Quando você compõe a música de um vídeo com o [Lyria](script.md#generated-music), o prompt de música vai para o Lyria com a duração da narração, no lugar do ElevenLabs Music. Quando a voz de um narrador é uma das vozes do Gemini, do Google ([Vozes de narração](ai-providers.md#narration-voices)), o texto de cada parte do roteiro (ou a frase de uma amostra de voz), com uma instrução curta de como ler, vai para o Gemini ser lido em voz alta, no lugar da ElevenLabs; a leitura de uma narração volta depois para o Gemini Transcribe dar o tempo das palavras. Tudo isso usa a sua chave do Gemini; o que o Google faz com o que recebe é coberto pela política dele. Uma captura que já está sendo importada fica com o provedor com que começou.
- **O seu plano Google AI** (o Google, pela linha de comando do Antigravity que você instalou): quando você marca a caixa no cartão do [plano Google AI](google-plan.md) e seleciona **Conferir** (ou escolhe o arquivo do programa, o que também o confere), o Bardo roda uma vez a sua própria linha de comando do Antigravity, e ela envia ao Google um pedido pequeno e fixo ("Reply with the single word OK. Use no tools.") com as instruções do próprio programa, na conta do seu plano. Nenhum dado do Bardo vai nele: nenhum canal, roteiro, arquivo, chave ou coisa lida do YouTube. O que você configurou na pasta de configuração do próprio Antigravity (regras, skills, plugins, hooks e servidores MCP) é do programa, e o Bardo não lê nem muda isso; toda ferramenta, inclusive as de MCP, é negada na execução. Pelos termos do Antigravity, é uma Interação: o Google pode usá-la para melhorar os produtos dele e os revisores dele podem lê-la, a menos que você tenha mudado isso nas configurações do Antigravity, e ela fica nas conversas salvas do programa no seu computador. O Bardo nunca lê o login do programa e nunca muda as configurações dele. Antes de você marcar a caixa, nada é enviado. Quando você depois escolhe o plano como a [rota do Google](google-plan.md#route) enquanto o Gemini escreve os textos (ou liga a troca dele para quando o crédito da chave do Gemini acabar), o que esta política diz que vai ao Gemini para escrever textos (ideias, roteiros, planos de cena, prompts, conferências, perguntas do Pergunte ao Bardo) vai ao Google por esse programa, uma execução por pedido, cada uma uma Interação sob os mesmos termos e guardada nas mesmas conversas salvas; imagens nunca vão por esse caminho. As configurações da execução negam toda ferramenta, então o programa não lê nenhum arquivo nem página da web para ela.
- **Os outros provedores** (ElevenLabs, Gemini, Higgsfield, Kling, BytePlus, Instagram, TikTok) recebem só o que você manda para narração, imagens, clipes e posts; nada disso vem do YouTube. Para clipes interpretados na BytePlus, o vídeo de controle e a aparência da tomada vão antes para um bucket seu de armazenamento de objetos, com nomes aleatórios, e o Bardo os apaga assim que o ModelArk não precisa mais deles ([No BytePlus ModelArk](capture.md#byteplus)).
- **Vídeos de referência** (API Gemini do Google): quando você adiciona um arquivo de vídeo a um [estilo aprendido](styles.md#reference-videos) e confirma que ele é seu ou que você pode usá-lo desta forma, o Bardo envia uma cópia pequena do trecho escolhido à API Gemini do Google para ser analisada. Nada é enviado antes da sua confirmação. O Bardo pede a remoção da cópia assim que a análise termina, e o Google a remove em até 48 horas de qualquer forma. O Bardo guarda o que foi escrito sobre o vídeo (descrições, medidas e momentos), nunca o vídeo, o som nem uma transcrição. O nome do arquivo e o seu rótulo não são enviados, e nada disso vem do YouTube.
- **Links do YouTube como vídeos de referência** (API Gemini do Google): quando você adiciona o link de um vídeo público do YouTube a um [estilo aprendido](styles.md#youtube-links), o Bardo envia o endereço do vídeo à API Gemini do Google, que assiste à parte escolhida por conta própria. O endereço é refeito a partir do id do vídeo, não enviado como você digitou, e é sempre um que você digitou ou colou, nunca tirado do que o Bardo lê do YouTube. O Bardo em si não abre, não baixa e não guarda o vídeo, não tira quadros, som nem transcrição dele e não pergunta nada ao YouTube sobre ele. O Bardo guarda o id do vídeo e o que foi escrito sobre ele (descrições, as estimativas do modelo e momentos). O seu rótulo não é enviado.
- **Ideias na linha de um estilo** (Claude, da Anthropic): quando você seleciona **Sugerir** em [Sugerir na linha de um estilo](themes-ranking.md#in-line), o Bardo envia, junto com o que qualquer sugestão de temas envia, a seção Temas desse estilo aprendido e, para cada vídeo de referência analisado dele, a linha que a análise escreveu sobre o assunto do vídeo, sem nenhum nome que o estilo deixa de fora de Temas. O nome do estilo e os arquivos, endereços e rótulos dos vídeos não são enviados.

- **Pergunte ao Bardo** (Claude, da Anthropic): uma pergunta que você envia com **Perguntar**, como descrito [abaixo](#ask-bardo).
- **Pesquisa do dossiê** (Claude, da Anthropic, que busca na web e lê páginas): quando você seleciona **Pesquisar** no [dossiê](dossier.md#research) de um vídeo, cada passada envia o título e o ângulo do vídeo, o nicho, o idioma e as notas estéticas do canal, as marcas que o vídeo usa e um foco: a instrução que você digitou para aquela execução, ou uma pergunta em aberto do dossiê. As buscas que ele faz e as páginas que lê ficam a cargo da Anthropic, sob a política dela. O planejamento e a escrita então enviam as notas das passadas e os endereços das páginas que elas leram. Nada mais é enviado: nenhum roteiro, arquivo, entrada que você digitou, chave ou qualquer coisa lida do YouTube. As notas, as perguntas e os termos de busca planejados e as entradas ficam no banco de dados do Bardo no seu computador.
- **Bíblia da história** (Claude, da Anthropic, sem busca na web): quando você seleciona **Escrever a bíblia da história** no [dossiê](dossier.md#story-bible) de um vídeo, o Bardo envia o título e o ângulo do vídeo, o nicho, o idioma e as notas estéticas do canal, as marcas que o vídeo usa, o desejo que você digitou para a história e as entradas confirmadas do dossiê (fatos, mitos e ficção, inclusive as que você digitou). Nada mais é enviado: nenhum roteiro, arquivo, entrada que aguarda ou foi rejeitada, endereço de fonte, chave ou qualquer coisa lida do YouTube. As entradas que ela escreve ficam no banco de dados do Bardo no seu computador.
- **Checagem do dossiê** (Claude, da Anthropic, sem busca na web): quando o Claude escreve o roteiro de um vídeo cujo [dossiê](dossier.md) tem uma entrada confirmada, e quando você seleciona **Conferir com o dossiê** ou **Conferir de novo** na [etapa Roteiro](script.md#dossier-check), o Bardo envia o roteiro salvo e as entradas confirmadas do dossiê (fatos, mitos e ficção, inclusive as que você digitou). Nada mais é enviado: nenhum arquivo, entrada que aguarda ou foi rejeitada, endereço de fonte, chave ou qualquer coisa lida do YouTube. O que a checagem encontra fica no banco de dados do Bardo no seu computador.
- **Acervos de mídia** (Wikimedia Commons, Openverse, a NASA Image and Video Library, Pexels e Pixabay, cada um só enquanto está ligado em [Configurações › Acervos de mídia](media-banks.md)): quando você seleciona **Buscar nos acervos** no [dossiê](dossier.md#media-pool) de um vídeo, o Bardo envia a cada acervo ligado os termos de mídia com que você busca, como pedidos de busca comuns com o nome e a versão do Bardo (o User-Agent dele) e, para o Pexels e o Pixabay, a sua chave. **Testar busca** envia uma palavra fixa. Depois o Bardo baixa as miniaturas dos resultados, uma prévia quando você seleciona **Prévia** e o arquivo de um candidato que você aprova. Como qualquer site, cada acervo e os servidores das miniaturas e dos arquivos dele (como o Flickr, os servidores de arquivos da Wikimedia ou da NASA, o Vimeo para algumas filmagens do Pexels) veem o endereço IP do seu computador. **Verificar as páginas de novo**, na [etapa Publicação](uploading.md#page-recheck), envia a cada acervo ligado os ids dos resultados dele que os renders do vídeo mostram (e, para o Pexels e o Pixabay, a sua chave), para ler de novo as páginas e as licenças. Um **acervo próprio** que você adiciona de um arquivo de descrição (em [Acervos próprios](media-banks.md#custom)) recebe o mesmo enquanto está ligado: os termos de mídia (ou a palavra fixa de **Testar busca**) no endereço de busca que o arquivo indica, com o nome e a versão do Bardo e, quando o arquivo pede, a sua chave desse acervo; as miniaturas e os arquivos dele só são baixados dos servidores que o arquivo lista. Os acervos próprios não são consultados por **Verificar as páginas de novo**. Nada de um vídeo, um roteiro, uma entrada ou dos seus arquivos é enviado a um acervo. As miniaturas ficam no seu computador por sete dias e só viajam para a Anthropic, na revisão de mídia abaixo; os arquivos aprovados ficam na pasta do vídeo com o que o acervo disse sobre eles.
- **Revisão de mídia** (Claude, da Anthropic, sem busca na web): quando você seleciona **Revisar os candidatos** no [dossiê](dossier.md#media-review) de um vídeo, o Bardo envia as miniaturas dos candidatos que revisa, nas cópias que o Bardo codificou de novo (512 pixels no lado maior, sem metadados), com os termos de mídia do vídeo e os nomes das entradas confirmadas do dossiê. Nada mais é enviado: nenhum título, autor ou endereço de candidato, nenhum roteiro, arquivo, texto de entrada, chave ou qualquer coisa lida do YouTube. O que a revisão escreve fica no banco de dados do Bardo no seu computador.
- **Mídia encontrada no plano de cenas** (Claude, da Anthropic, Gemini, do Google, e os modelos de vídeo): quando o dossiê de um vídeo tem mídia aprovada ou importações declaradas, [Planejar cenas](scenes.md#found) também envia ao Claude, para até 60 delas, se cada uma é imagem ou filmagem, a duração e o tamanho, o que a revisão de mídia escreveu que ela mostra (ou o título no acervo antes de uma revisão, ou o nome do arquivo de uma importação declarada como estava no seu computador) e os nomes das entradas confirmadas que ela ilustra. Nenhum arquivo, miniatura, endereço, autor ou crédito é enviado. Uma cena desenhada ao lado de mídia encontrada pode enviar ao Gemini a linha que a revisão de mídia escreveu sobre o visual dessa mídia (como você a editou, se editou). Uma [ponte de IA](editor.md#bridge) cujo corte encosta em mídia encontrada (uma cena encontrada, uma filmagem encontrada no corte ou um clipe feito a partir dela) envia o quadro dessa mídia ao modelo de vídeo que você escolher, só quando a licença permite alterações e a revisão de mídia a leu sem aviso de pessoa ou menor; uma importação declarada que não seja sua nunca é enviada. Um clipe que [começa da cena anterior](clips.md#follow-on) envia ao modelo de vídeo o último quadro que o corte mostra dessa cena (um quadro do clipe dela, a imagem dela ou um quadro de mídia encontrada, sob as mesmas regras de uma ponte) e, quando termina na imagem da cena, também essa imagem.

Cada um desses serviços trata o que recebe pela sua própria política de privacidade. Nada vai para quem faz o Bardo nem para mais ninguém. [Exportar diagnóstico](about.md#diagnostics) gera um arquivo que só você decide compartilhar, com toda chave, token e nome de conta mascarados.

<a id="ask-bardo"></a>
## Pergunte ao Bardo

Nada é enviado enquanto você digita no campo do Guia: a busca do guia roda no seu computador. Só **Perguntar** envia uma pergunta à Anthropic, com a chave do Claude do app ([Pergunte ao Bardo](ask-bardo.md)). Ela envia:

- o que você digitou, como digitou, com qualquer chave salva que esteja ali mascarada, e, numa pergunta seguinte, as perguntas e respostas anteriores da conversa;
- trechos do próprio guia do Bardo, e a lista das páginas e seções dele;
- fatos sobre como o app está: a versão do Bardo, o lugar de onde você perguntou, os lugares para onde uma resposta pode apontar e se eles podem ser usados agora, o projeto e o vídeo abertos pelo nome, quantos itens o projeto e a biblioteca global têm, as etapas e o próximo passo do vídeo, quais provedores têm chave e quais orçamentos chegaram ao limite, quais redes têm conta, quantas tarefas estão rodando e os tipos das últimas tarefas que falharam.

O Bardo nunca acrescenta uma chave, um token, um roteiro, um briefing, um prompt, uma imagem, um clipe, uma gravação, um caminho de arquivo, os detalhes de uma tarefa que falhou, nada lido do YouTube, nem texto vindo de um provedor ou de uma rede. Suas perguntas e as respostas ficam no banco de dados do Bardo no seu computador, as últimas 50 conversas, até você excluí-las; o texto das perguntas nunca é escrito no log.

<a id="cookies"></a>
## Cookies

O Bardo não guarda cookies e não coloca nada no seu dispositivo para rastrear você. O navegador abre páginas do Google só enquanto você conecta um canal, sob as políticas do próprio Google.

<a id="revoke"></a>
## Remover o acesso do Bardo

**Desconectar**, no cartão da conta do YouTube em [Contas](network-accounts.md), revoga o acesso do Bardo no Google e apaga na hora os números de dono e as curvas de retenção do canal, junto com os números dele mais velhos que o limite de 30 dias. Você também pode remover o acesso do Bardo a qualquer momento na [página de segurança da sua conta do Google](https://security.google.com/settings/security/permissions); o Bardo percebe em até um dia e apaga o que esse acesso deu, como descrito acima.

<a id="delete"></a>
## Apagar seus dados do YouTube

**Apagar dados do YouTube**, em [Configurações › Sobre](about.md#privacy), apaga na hora todo dado que o Bardo leu do YouTube: pesquisa de nichos, ranqueamentos de tema, e os números e curvas de retenção dos seus posts. Nada muda no YouTube, e ficam seus canais, temas, projetos, conexões e o link de cada post. Para remover tudo o que o Bardo guarda, desinstale-o e apague as pastas dele, como lista [Onde ficam seus dados e chaves](data-and-keys.md).

<a id="changes"></a>
## Mudanças nesta política

Quando o Bardo passar a usar dados de um jeito que esta política não descreve, a política muda antes e o Bardo pede que você a aceite de novo antes de usar o YouTube. As versões anteriores estão no histórico desta página no [repositório do Bardo](https://github.com/fernandolisboa/bardo/commits/main/docs/guide/pt-BR/privacy.md).

<a id="contact"></a>
## Contato

Dúvidas sobre esta política ou um pedido sobre seus dados: abra uma issue no [GitHub](https://github.com/fernandolisboa/bardo/issues). Como o Bardo guarda seus dados só no seu computador, os passos acima são como você vê, muda ou apaga esses dados.
