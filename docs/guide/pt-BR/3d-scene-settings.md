---
id: 3d-scene-settings
title: Cenas 3D
group: reference
place: settings/3d-scenes
tour: 3d-scene-settings
---

# Cenas 3D

As cenas 3D são desenhadas pelo [Blender](https://www.blender.org/), um programa gratuito que você mesmo instala. [Configurações › Cenas 3D](bardo:go/settings/3d-scenes) o encontra, testa e escolhe a placa que desenha. Testar e desenhar é grátis: tudo roda aqui, e nada é enviado a lugar nenhum. Só mandar [escrever](scenes.md#3d-written) uma cena usa um provedor de IA, e é pago. [Mostre para mim](bardo:tour/3d-scene-settings).

<a id="blender"></a>
## O seu Blender

O Bardo desenha com o Blender **4.5 LTS** e com o **5.2 LTS ou mais novo**. Ele nunca instala, atualiza nem muda o Blender.

1. Baixe o instalador para Windows (`.msi`) em [blender.org](https://www.blender.org/download/) e execute-o com as opções que ele já traz.
2. Volte a esta aba. **Desenhar com** mostra **Automático**: o Blender mais novo no lugar que o instalador usa.

**Usar outro…** escolhe o programa de um Blender instalado em outro lugar. Um descompactado à mão de um `.zip`, ou vindo da Microsoft Store, costuma ser recusado com **Instale o Blender com o instalador dele**: o isolamento não consegue ler a pasta, e o Bardo não muda permissões de uma pasta que não criou.

<a id="isolation"></a>
## Como ele roda

O que monta uma cena 3D é um pequeno programa, então o Bardo não confia nele, nem quando foi o próprio Bardo que o escreveu, e menos ainda quando [foi um modelo de texto](scenes.md#3d-written). A cada vez, o Blender roda sem aparecer e isolado pelo Windows: sem rede, sem poder abrir os seus arquivos, as suas senhas salvas, a sua área de transferência ou a sua tela, e sem poder iniciar outro programa. Ele só escreve em uma pasta feita para aquela vez, removida depois. Uma execução que demora demais, ou que enche a memória ou o disco, é encerrada.

Ele ainda consegue ler o que qualquer programa no Windows consegue: os nomes dos programas instalados e a sua parte do registro do Windows, com os arquivos recentes e o que outros programas escreveram ali.

<a id="test"></a>
## O teste

Nada é desenhado com um Blender que não passou. **Testar** ([mostrar](bardo:show/settings/3d-scenes#settings-blender-test)) leva alguns minutos, em três etapas:

1. **Ele inicia isolado** e diz a versão dele.
2. **Ele tenta sair.** O Bardo roda um script que tenta todas as saídas que conhece: ler um arquivo seu, alcançar a rede, fotografar a tela, iniciar um programa e mais trinta. Cada uma precisa falhar. Algumas dessas tentativas podem fazer o seu antivírus avisar: são do próprio teste, e desfazem o que fazem.
3. **Ele desenha um mapa pequeno** em cada placa de vídeo e no processador, e o Bardo compara com o que deveria ser.

**Não copie nada até terminar.** O Bardo confere se a sua área de transferência muda, sem nunca olhar o que há nela, e não consegue distinguir uma cópia sua de uma feita pelo script. Se você copiou, ele refaz essa etapa uma vez e depois pede que você tente de novo.

| O que aparece | O que fazer |
| --- | --- |
| Instale o Blender com o instalador dele | Remova o que você tem e instale com o `.msi` de blender.org |
| O Blender não iniciou | Abra-o uma vez à mão e teste de novo |
| Outro programa fechou o lugar onde o Blender roda isolado | Feche os outros programas ou reinicie o Windows. Não é defeito do Blender |
| Algo saiu do isolamento | Atualize o Windows e o Blender e teste de novo. Enquanto não passar, o Bardo não usa este Blender |
| O mapa de teste não saiu direito | Atualize o driver da placa de vídeo e o Blender |
| Algo foi copiado durante o teste | Teste de novo sem copiar nada |
| Nada foi copiado desde que você entrou no Windows | Copie um texto qualquer e teste de novo: sem nenhuma cópia antes, não dá para contar mudanças |

Depois de uma mudança do Blender, do Windows, do driver da placa de vídeo ou do próprio teste do Bardo, a aba pede o teste de novo.

**Copiar o relatório** põe o último teste na área de transferência, em inglês: versões, cada tentativa, cada placa e o tempo dela. O seu nome de usuário do Windows é retirado dele.

<a id="device"></a>
## O que desenha

Depois do teste, **Placa ou processador** lista o que passou, com o tempo de um quadro pequeno. Uma placa que não passou aparece abaixo pelo nome, com o que fazer. **Automático** usa a primeira placa que passou, e o processador só quando nenhuma passou. Escolha uma e só ela desenha: quando ela deixa de funcionar, o desenho para e avisa. O Bardo nunca põe o processador no lugar dela, porque o que leva minutos em uma placa pode levar horas no processador.

A escolha e o resultado do teste ficam só aqui.
