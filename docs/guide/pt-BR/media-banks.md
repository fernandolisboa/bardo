---
id: media-banks
title: Acervos de mídia
group: reference
place: settings/media-banks
tour: media-banks
---

# Acervos de mídia

[Configurações › Acervos de mídia](bardo:go/settings/media-banks) guarda os acervos de mídia em que o [dossiê](dossier.md#media-pool) de um vídeo busca imagens e filmagens sob uma licença aberta, cada um com o seu interruptor e, nos que pedem, a sua chave gratuita. [Mostre para mim](bardo:tour/media-banks).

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

<a id="custom"></a>
## Acervos próprios

Um acervo sem adaptador no Bardo pode ser descrito num arquivo e adicionado em **Acervos próprios**: **Adicionar um acervo de um arquivo** aceita um arquivo YAML (`.yaml` ou `.yml`) ou JSON (`.json`) com o mesmo formato. O arquivo diz como buscar no acervo, onde vai a chave, onde fica cada parte de um resultado na resposta do acervo, como ler os valores de licença e quais servidores ele usa:

```yaml
format: 1
name: Example Archive
version: 1          # raise it when the description changes
home: https://archive.example.org
kinds: [picture, footage]

search:
  url: https://api.archive.example.org/search?q={query}&page={page}&per_page={per_page}&type={kind}
  kind_values:
    picture: image
    footage: video
  key:              # optional; the key itself is typed in Settings
    in: header      # or: query
    name: Authorization
    prefix: "Key "

results: /items     # where the list of results is in the response
fields:
  id: /id
  title: /title
  author: /creator/name
  author_page: /creator/url
  page: /url
  thumbnail: /preview/small
  file: /files/original
  width: /width
  height: /height
  seconds: /duration
  licence: /license

licences:           # the bank's value: Bardo's code
  cc0: cc0
  by-4.0: cc-by-4.0
  pdm: public-domain

hosts:
  - api.archive.example.org
  - files.archive.example.org
requests_per_minute: 30
cache_hours: 24
```

- `format` é sempre `1`. `version` é sua: aumente quando mudar a descrição. `kinds` tem `picture` (imagens), `footage` (filmagens) ou os dois; um acervo que oferece os dois precisa de `{kind}` no endereço de busca e de uma palavra para cada tipo em `kind_values`.
- O endereço de busca é `https`, tem `{query}` onde entra o termo e pode ter `{page}`, `{per_page}` e `{kind}`. O servidor dele e cada servidor em que ficam os arquivos e as miniaturas de um resultado precisam estar em `hosts`, na porta padrão, e as páginas de um resultado precisam estar lá ou no servidor de `home`: um endereço IP, `localhost`, um nome local, um curinga ou o servidor de uma rede social nunca é aceito, e nada é buscado num servidor que o arquivo não lista.
- `results` e `fields` são JSON Pointers na resposta do acervo, que precisa ser JSON. `id`, `page`, `thumbnail`, `file` e `licence` são obrigatórios.
- `key` é opcional: `in: header` envia a chave no cabeçalho `name` (com `prefix` antes), `in: query` acrescenta a chave ao endereço de busca como `name`. A chave em si nunca vai no arquivo: você digita no campo de chave do acervo, e o Bardo a guarda no Gerenciador de Credenciais do Windows e só a envia nas buscas desse acervo. Um cabeçalho como `Host`, `Cookie` ou `User-Agent` é recusado, e também um endereço de busca com valor para um parâmetro cujo nome lembra chave, token, segredo, assinatura, autenticação, senha ou credencial (key, token, secret, signature, auth, password, credential).
- `licences` liga os valores do próprio acervo (comparados sem diferenciar maiúsculas e sem espaços nas pontas) aos códigos do Bardo, escritos exatamente assim: `public-domain`, `cc0`, `cc-by-4.0` e as outras versões CC BY, e `cc-by-sa-4.0` e as outras versões CC BY-SA, oferecidas só enquanto [licenças CompartilhaIgual](dossier-settings.md#share-alike) são permitidas. Um valor que o arquivo não liga é desconhecido e o resultado nunca aparece. Qualquer outro código, como uma licença NãoComercial, `us-gov` ou a licença própria de um acervo como a do Pexels, é recusado ao adicionar o arquivo.
- `requests_per_minute` é opcional (30 quando falta, no máximo 600). `cache_hours` guarda as respostas do acervo neste computador por essa quantidade de horas (nenhuma quando falta, no máximo uma semana).

Um arquivo que não segue isso é recusado com o motivo e, quando dá para saber, a linha. Chaves desconhecidas ou repetidas, âncoras, aliases e tags do YAML, vários documentos num arquivo e arquivos acima de 64 KB são recusados, para que um arquivo signifique uma coisa só.

Um acervo adicionado fica desligado e marcado **Não testado**. O campo dele mostra a versão, o que ele oferece em quais servidores e os valores de licença que liga; selecione **Testar busca**, que mostra os primeiros resultados com a licença em que cada um seria oferecido (ou quantos uma busca deixaria de fora, fora dos servidores do arquivo ou com um valor que ele não liga), e quando o teste encontra resultados que uma busca manteria, **Buscar neste acervo** pode ser ligado. Essas licenças são a afirmação da descrição, não a palavra de um acervo conferida pelo Bardo: cada candidato guarda o valor que o acervo deu com o nome e a versão da descrição, e as revisões de publicação e de envio mostram como cada valor foi lido. Adicionar um arquivo com o mesmo `name` de um acervo próprio o substitui: a nova versão fica desligada e é testada de novo, e a chave só continua se a nova versão a envia ao mesmo servidor de busca do mesmo jeito; senão ela é apagada, para que uma descrição não leve a sua chave para outro lugar. Um acervo embutido não pode ser substituído. **Remover acervo** apaga a descrição e a chave; o que já foi aprovado mantém o registro de licença. Os acervos próprios não são consultados por **Verificar as páginas de novo**. Uma descrição vai no [arquivo de configurações](backup.md#settings-file) desligada, e a chave só quando você a marca.

<a id="sent"></a>
## O que uma busca envia

Cada acervo ligado recebe os termos de mídia da busca, como requisições de busca simples com o nome e a versão do Bardo e, no Pexels e no Pixabay, a sua chave. **Testar busca** envia uma palavra fixa. Depois o Bardo busca as miniaturas dos resultados, uma prévia quando você seleciona **Prévia** e o arquivo de um candidato que você aprova, só dos servidores que o Bardo aceita para aquele acervo (no Openverse, os do Flickr e da Wikimedia; no Pexels, também os do Vimeo). Como qualquer site, os acervos e os servidores dos arquivos deles veem o endereço IP do seu computador. Nada de um vídeo, de um roteiro, de uma entrada ou dos seus arquivos é enviado, como diz a [política de privacidade](privacy.md#shared).
