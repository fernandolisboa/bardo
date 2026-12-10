---
id: media-banks
title: Acervos de mídia
group: reference
place: settings/media-banks
tour: media-banks
---

# Acervos de mídia

[Configurações › Acervos de mídia](bardo:go/settings/media-banks) guarda os acervos de mídia em que o [dossiê](dossier.md#media-pool) de um vídeo busca imagens e filmagens sob uma licença aberta, cada um com o seu interruptor e, nos que pedem, a sua chave gratuita. [Mostre a aba](bardo:tour/media-banks).

<a id="banks"></a>
## Os acervos

Cada acervo mostra o que oferece, as licenças dos resultados e como o Bardo segue as regras dele. **Buscar neste acervo** liga ou desliga o acervo; **Buscar nos acervos**, na aba Mídia de um dossiê, busca em cada acervo ligado. **Testar busca** envia ao acervo uma palavra fixa e diz quantos resultados ele deu, ou por que não respondeu. **Abrir o site do acervo** abre a página inicial dele. A busca é grátis.

- **Wikimedia Commons**: imagens e filmagens em domínio público, CC0, CC BY e CC BY-SA. Sem chave. O Bardo se identifica em cada requisição e faz no máximo duas requisições por segundo, como a Wikimedia pede.
- **Openverse**: imagens de coleções abertas como Flickr e Commons, sob as mesmas licenças. Sem chave; o Bardo faz no máximo uma requisição por segundo, e só são oferecidos arquivos nos servidores do Flickr e da Wikimedia.
- **NASA Image and Video Library**: imagens e filmagens que são obras do governo federal dos EUA. Sem chave. Um resultado creditado a outra pessoa ou instituição não é oferecido. Os logotipos e insígnias da NASA nunca são usados como marca, e nada pode sugerir endosso da NASA.
- **Pexels**: fotos e filmagens sob a licença do Pexels. Precisa de uma chave gratuita; o Pexels permite 200 requisições por hora, então uma busca grande pode usar quase toda a cota de uma hora, e depois dela o Pexels fica de fora até a hora passar. Onde aparecem resultados dele, o Bardo cita o Pexels com um link.
- **Pixabay**: imagens e filmagens sob a licença de conteúdo do Pixabay. Precisa de uma chave gratuita; no máximo 100 requisições por minuto, e as respostas ficam neste computador por um dia, como o Pixabay pede. Onde aparecem resultados dele, o Bardo cita o Pixabay com um link. Uma imagem dele só pode ser aprovada depois que a [revisão de mídia](dossier.md#media-review) a leu e não viu logo nem marca.

Os acervos que não pedem chave ficam ligados até você desligá-los; Pexels e Pixabay ficam desligados até a chave ser salva. Um acervo que responde *requisições demais* fica fora do resto daquela busca, e o Bardo espera o tempo que o acervo pede antes de buscar nele de novo. O interruptor vai junto no [arquivo de configurações](backup.md#settings-file).

<a id="keys"></a>
## Chaves gratuitas

Pexels e Pixabay pedem uma chave gratuita sua: **Obter uma chave gratuita** abre a página onde você se cadastra para ter uma. Cole a chave e selecione **Salvar chave**: o Bardo a guarda no Gerenciador de Credenciais do Windows, liga o acervo e envia a chave só para ele. **Remover chave** apaga a chave e desliga o acervo. Uma chave nunca é mostrada de novo, escrita num log ou guardada num projeto; ela vai no [arquivo de configurações](backup.md#settings-file) só quando você a marca.

<a id="sent"></a>
## O que uma busca envia

Cada acervo ligado recebe os termos de mídia da busca, como requisições de busca simples com o nome e a versão do Bardo e, no Pexels e no Pixabay, a sua chave. **Testar busca** envia uma palavra fixa. Depois o Bardo busca as miniaturas dos resultados, uma prévia quando você seleciona **Prévia** e o arquivo de um candidato que você aprova, só dos servidores que o Bardo aceita para aquele acervo (no Openverse, os do Flickr e da Wikimedia; no Pexels, também os do Vimeo). Como qualquer site, os acervos e os servidores dos arquivos deles veem o endereço IP do seu computador. Nada de um vídeo, de um roteiro, de uma entrada ou dos seus arquivos é enviado, como diz a [política de privacidade](privacy.md#shared).
