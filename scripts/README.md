# Scripts

## Smoke test do RAG com Ollama real

O script `smoke_test_embeddings.py` testa a conexão com `POST /api/embed`, gera embeddings para dois textos sintéticos, grava-os em SQLite temporário e verifica se uma consulta idêntica recupera o trecho esperado.

~~~bash
ollama pull embeddinggemma
.venv/bin/python scripts/smoke_test_embeddings.py --model embeddinggemma
~~~

O nome `embeddinggemma` é um modelo de exemplo documentado pelo Ollama; pode ser substituído por outro modelo de embeddings compatível. A aplicação não baixa modelos automaticamente.

Opções:

~~~bash
.venv/bin/python scripts/smoke_test_embeddings.py --model NOME_DO_MODELO --url http://127.0.0.1:11434 --timeout 90
~~~

O teste usa apenas dados sintéticos e armazenamento temporário, removido ao terminar. Não lê documentos do usuário, não altera o índice da aplicação e não testa qualidade semântica em corpus real. Um resultado aprovado confirma conectividade, dimensionalidade e o caminho vetorial básico, não a qualidade do modelo para RAG.



## Benchmark sintético de recuperação

O script `evaluate_rag.py` cria quatro documentos sintéticos em diretório temporário, indexa-os e avalia quatro perguntas com documentos relevantes conhecidos. Mede precision@k, recall@k, MRR e cobertura em nível de documento. Pode executar somente busca lexical ou busca híbrida com um modelo Ollama.

~~~bash
.venv/bin/python scripts/evaluate_rag.py
.venv/bin/python scripts/evaluate_rag.py --model embeddinggemma:latest
.venv/bin/python scripts/evaluate_rag.py --model qwen3-embedding:0.6b
~~~

Use o mesmo `--k` e as mesmas consultas para comparar modelos. A saída inclui as fontes de recuperação realmente utilizadas, quantidade de vetores e resultados por pergunta. O corpus é sintético e temporário; o benchmark é um microteste reproduzível, não substitui avaliação em documentos reais, avaliação humana ou validação factual.

## Coleta pareada de energia RAPL — BA Core

O script `ba_core_rapl_capture.py` coleta evidência RAPL em Linux com processador Intel e dois domínios identificáveis: um domínio `package-*` e um domínio `core` aninhado nele, ambos com a mesma faixa máxima de contador. Ele executa os cinco workloads do benchmark BA Core, com 4.096 regiões e 4.000 iterações persistentes, em cinco pares idle/active por workload por padrão.

Antes de executar, atualize para a branch validada, confirme que a árvore Git está limpa e não inicie outra carga pesada no host. Execute a partir da raiz do repositório:

~~~bash
python scripts/ba_core_rapl_capture.py --preflight
~~~

O modo `--preflight` valida a árvore Git, compila o benchmark, confere o SHA emitido, localiza package/core e exibe os metadados do host. Não lê deltas de energia, não cria CSV e não inicia a série experimental. Execute-o primeiro; só inicie a coleta completa depois de revisar o resultado.

Para iniciar a matriz:

~~~bash
python scripts/ba_core_rapl_capture.py
~~~

O coletor solicita autenticação `sudo` uma vez e usa privilégios somente para ler os contadores RAPL. O binário de benchmark é compilado e executado como usuário normal; o coletor não escreve em sysfs, não muda governor, clocks, afinidade, drivers, firmware ou configuração da GPU.

Por padrão, produz dois arquivos temporários:

- `/tmp/ba-core-rapl-v1-<SHA>.csv`: 25 linhas brutas, uma por par idle/active, com leituras inicial/final dos domínios, deltas, durações monotônicas, SHA, identidade do workload e energia incremental calculada;
- `/tmp/ba-core-rapl-v1-<SHA>.meta.json`: host, domínios, faixas de contador, condições observadas, parâmetros e resumos estatísticos por workload.

Opções:

~~~bash
python scripts/ba_core_rapl_capture.py --pairs 5 --idle-seconds 5
python scripts/ba_core_rapl_capture.py --pairs 7 --idle-seconds 5 --output /tmp/ba-rapl-repeat.csv
~~~

São exigidos pelo menos três pares por workload. O script recusa árvore Git suja, exige SHA completo, valida a revisão embutida na saída do benchmark e não sobrescreve arquivos existentes. A ordem dos workloads é rotacionada entre rodadas. O tempo de cada bracket é medido com relógio monotônico e o baseline idle de cada par é aplicado somente à duração active correspondente.

A energia `package` é do pacote CPU inteiro do host; não é energia atribuída exclusivamente às instruções da BA. O domínio `core` é aninhado no pacote, deve ser relatado separadamente e nunca somado ao package. O coletor não mede energia de GPU, VRAM, PCIe, DRAM isolada ou tomada de parede. Registros com `profile_eligible=false` permanecem no CSV bruto para auditoria e não devem ser importados como perfis válidos.

O coletor deliberadamente falha quando não encontra exatamente um package e um domínio core aninhado compatível. Não infere domínios ausentes nem substitui leituras por zero. Se a execução for interrompida, o CSV parcial e os metadados com estado `in_progress` devem ser tratados como incompletos.


## Compatibilidade com perfis de custo

A versão inicial do coletor RAPL (`ba_core_rapl_capture.py`) preserva CSV e metadata JSON com os domínios físicos observados, mas seu fingerprint canônico v1 não equivale ao fingerprint RAPL-aware v2 exigido pelo catálogo atual. Portanto, `profile_eligible` indica apenas validade local do par de medição; não indica compatibilidade para exact-match nem autorização para importar o perfil. Consulte `docs/BA_EXECUTION_COST_PROFILES.md` antes de interpretar ou reutilizar capturas históricas.
