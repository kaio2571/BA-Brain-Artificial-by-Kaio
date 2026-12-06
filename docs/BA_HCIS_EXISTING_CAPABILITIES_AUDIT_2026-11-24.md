> **Documento histórico importado (2026-12-06):** auditoria realizada no repositório upstream em 2026-11-24, PR #104 / HEAD `be3548b471a03c955ed1c95224da4e03551e4e25`. Seus caminhos, SHAs, status de PR e resultados de Zyphon pertencem àquele snapshot do upstream; não são a baseline atual do fork. Consulte `docs/BA_BACKBONE_INTEGRATION_AUDIT_2026-12-06.md` para a reconciliação atual deste fork.

# BA HCIS — Auditoria de capacidades existentes e reutilização

**Snapshot:** 2026-11-24  
**Tipo:** auditoria documental de repositório; sem alteração de código  
**Repositório:** K410Sh4/BA-Brain-Artificial-by-Kaio  
**Main examinada:** a48c38292626304a2587ad3a1e07b7cf6b2a398c  
**PR #14:** 21a76069b65e5cb39fbc8da1736024cb339f897d  
**PR #63:** c94a25dad4027a298aac04a05b1180a41ad851ae

## 1. Objetivo

Identificar mecanismos existentes que possam ser reutilizados pelo HCIS, evitando criar coletores, contratos, perfis ou autoridades paralelos.

A auditoria separa inventário/identificação, telemetria, perfis de recursos, compatibilidade de recursos, resolução/instalação de drivers e autoridade de plataforma. Essas funções não são equivalentes.

## 2. Estado GitHub relevante

| Item | Branch / HEAD | Estado observado | Consequência |
|---|---|---|---|
| Main | main / a48c38292626304a2587ad3a1e07b7cf6b2a398c | Baseline integrada | BA Core BodyAwareness, BodySurvey, hardware telemetry e providers Linux estão presentes |
| PR #14 — integração unificada | integration/unified-architecture-v1 / 21a76069b65e5cb39fbc8da1736024cb339f897d | Aberta, Draft, base main, mergeable=false | HardwareProfiler/model_hub e NeuralInjector adaptive hardware permanecem em branch; não tratar como integrados |
| PR #63 — UEFI Foundation | feature/ba-backbone-uefi-foundation-v0.1 / c94a25dad4027a298aac04a05b1180a41ad851ae | Aberta, Draft, base main, mergeable=true | UEFI discovery continua em branch e não integrada |
| PR #68 — mapa arquitetural | docs/ba-complete-architecture-map-v1 / e7dcf9070c66e7853b7519c7689edcb2c10d780a | Aberta, pronta para revisão | Fonte documental de ownership usada nesta auditoria |
| PR #104 — HCIS | docs/ba-hcis-hardware-compatibility-v1 / a410816e2d8894d8b3da2247a6a2f9cfc2652c27 | Aberta, Draft, base PR #68 | Especificação HCIS ainda não integrada à main |

O estado mergeable é uma observação transitória do GitHub, não aprovação técnica ou autorização de merge.

## 3. Capacidades encontradas

### 3.1 HardwareProfiler — model_hub/hardware.py (PR #14)

**O que existe:** perfil local de SO, arquitetura, CPU, contagem de CPUs lógicas, RAM total/disponível, espaço livre do diretório de dados e aceleradores. No Linux, GPUs são observadas via /sys/class/drm/card*/device; quando expostos, registra IDs PCI vendor/device/subsystem, driver vinculado, VRAM e busy percent.

**Limites:**
- não é enumerador PCI genérico;
- não enumera USB, NICs, áudio, HID, controladores de armazenamento ou todos os dispositivos PCI;
- não coleta topologia completa de CPU/cache/NUMA/PCIe;
- disk_free_bytes é espaço livre de um caminho, não inventário de dispositivos/partições;
- é perfil de recursos, não resolvedor de drivers;
- código permanece na PR #14, não na main.

**Reutilização:** aproveitar a leitura DRM e os campos de perfil para GPU/recursos depois da revisão da PR #14 e da definição do schema HCIS. Não criar um segundo coletor de GPU.

### 3.2 CompatibilityEngine — model_hub/compatibility.py (PR #14)

Avalia requisitos de recursos de modelos contra HardwareProfile e conserva UNKNOWN quando faltam evidências. Não avalia driver, ABI, firmware ou compatibilidade do dispositivo, nem instala drivers.

**Reutilização:** aproveitar o princípio conservador compatible / incompatible / unknown; manter compatibilidade de dispositivo/driver/firmware/kernel como domínio HCIS separado.

### 3.3 NeuralInjector Adaptive Hardware — core/neuralinjector/resources.py (PR #14)

Fornece snapshot de hardware, perfis canônicos, requisitos, orçamento lógico, relatório de compatibilidade e recomendações. Sua documentação afirma explicitamente que não controla quotas físicas, não altera offload do Ollama, não aplica limites de GPU/cgroups e que GPU detectada não prova backend CUDA/ROCm/Vulkan inicializado.

**Reutilização:** NeuralInjector deve consumir perfis e recomendações qualificados; não deve virar inventário paralelo ou instalador de drivers.

### 3.4 BA Core — contratos, BodySurvey e providers (integrados na main)

Arquivos verificados diretamente em main, commit a48c38292626304a2587ad3a1e07b7cf6b2a398c:
- ba_core/src/hardware_telemetry.rs — blob 3b42a41e353070885555c7df4b5bb857c303d713;
- ba_core/src/body_survey.rs — blob 67d0b5a6b81017cfd52ae80d1716d2cb26c6d023;
- ba_core/src/body_awareness.rs — blob 89a8bc38eca84ce39439387aa2d7aba215e9682e;
- ba_core/src/linux_proc_telemetry.rs — blob 45761c369aa50e0051c28a059e8c98cd2f2850ac;
- ba_core/src/linux_hwmon_telemetry.rs — blob f5918eabbde0c78948dc066c381da7f4c6546a77;
- ba_core/src/linux_process_memory_telemetry.rs — blob bc17981d6b89d63b900c1a736cbbee540b5ccddc;
- docs/BA_CORE_V0.9_HARDWARE_INTERFACE_AND_TELEMETRY_CONTRACT.md.

**O que existe e está integrado:**
- contrato tipado de métricas, unidades, escopos, relógios, status, proveniência, confiança e frescor;
- BodyTelemetryProvider query-only, sem método de escrita;
- BodySurvey agrega providers independentes, preservando status e proveniência;
- provider procfs lê CPU agregado, memória e contadores de dispositivos de bloco; taxas dependem de amostras sucessivas;
- provider hwmon usa allowlist de drivers e atributos de temperatura explicitamente RO;
- provider de memória de processo/cgroup distingue RSS, contabilidade leaf e limites de ancestrais;
- BodyAwareness mantém baseline passivo por dispositivo e detecta divergências persistentes.

**Limites:**
- BodySurvey é agregador de telemetria, não inventário completo;
- BodyAwareness recebe BodyProfile/telemetria externamente; não descobre hardware por conta própria;
- IDs numéricos locais de DeviceProfile não são identidade física persistente;
- procfs/hwmon não fornecem resolvedor de driver/firmware nem ciclo de instalação;
- a documentação BA_CORE_V0.7.1_BODY_AWARENESS_IMPLEMENTATION.md ainda descreve a linha como isolada e não conectada ao K.BA, APIs de descoberta do SO e Adaptive Resource Manager. Essa declaração documental precisa de reconciliação própria; a presença do código na main não prova que essas integrações operacionais ocorreram;
- a presença desses módulos na main não demonstra inventário físico PCI/USB completo.

**Reutilização:** HCIS fornece inventário e identidade qualificados; providers seguem usando hardware_telemetry/BodyTelemetryProvider; BodySurvey agrega observações; BodyAwareness/SelfModel consomem perfis e observações. Não misturar schema de inventário com schema de métricas.

### 3.6 Build provenance — BA Core (integrado na main)

Arquivo: `ba_core/src/build_provenance.rs` (`5e9588561f0d5167d95d4527144b7e57ed74764e`) e `ba_core/build.rs` (`609a455db418c7dd3d1f25b10a591150b940f504`) no snapshot `main` `a48c38292626304a2587ad3a1e07b7cf6b2a398c`.

**O que existe:** o build script embute a revisão Git de 40 caracteres do código BA Core somente quando os caminhos-fonte definidos estão limpos e Git consegue validar o commit. `compiled_source_revision()` devolve `None` para source archives, metadados indisponíveis, revisão inválida ou build com fontes modificadas/untracked.

**Limite explícito:** o próprio módulo afirma que essa revisão não é atestação criptográfica nem prova de supply chain. Não verifica assinatura/hash de pacote do SO, identidade de empacotador, firmware, licença ou arquivo instalado. `ba_core/Cargo.toml` no snapshot auditado não declara dependências Cargo externas.

**Reutilização:** usar `compiled_source_revision()` para rastrear a revisão-fonte de componentes BA, sem criar um segundo mecanismo de identificação de revisão. Não usá-lo como verificador de pacote ou trust anchor. Verificação Arch `.sig` e assinatura PKCS#7 de `regulatory.db.p7s` permanecem etapas distintas e pertencem aos trust stacks correspondentes do host/kernel.

### 3.5 BACKBONE UEFI Foundation — PR #63

Arquivos examinados: ba_backbone/src/hardware_discovery.rs, device_identity.rs, storage_identity.rs, gpt.rs e docs/BA_BACKBONE_UEFI_FOUNDATION.md.

**O que existe:** aplicação EFI no_std x86_64; descoberta de identidade de firmware e memory map UEFI; enumeração de handles Block I/O; metadados de mídia/geometry/Device Path; correlação pai/partição na sessão atual; parser Device Path; avaliação de identidade GPT; probe GPT opt-in e read-only; testes CI/QEMU OVMF em topologias virtuais especificadas.

**Limites explícitos:**
- inventário de memória e dispositivos expostos por Block I/O, não inventário genérico de todos os dispositivos;
- não implementa enumeração geral PCI/PCIe, USB, rede, teclado/mouse ou GPU;
- Device Path/fingerprint/ordem de handles são evidência topológica/diagnóstica, não identidade física persistente entre boots;
- QEMU demonstra somente a topologia virtual testada, não hardware físico;
- não há instalador, escrita de disco, Bootstrap, kernel handoff, ExitBootServices(), supervisor operacional ou ambiente nativo completo;
- PR #63 permanece Draft e não integrada à main.

**Reutilização:** preservar UEFI como provider específico de firmware/boot/storage. Não atribuir a ele semântica de inventário de dispositivos que não expõem os protocolos consultados.

## 4. Matriz de capacidade versus lacuna HCIS

| Capacidade | Existente | Lacuna |
|---|---|---|
| CPU/RAM/OS básicos Linux | Parcial em HardwareProfiler (PR #14) e procfs (main) | Schema comum, topologia detalhada e qualidade por campo |
| GPU via DRM sysfs | Parcial, Linux, em HardwareProfiler (PR #14) | Enumerador multi-classe e validação separada de driver/firmware/backend |
| Temperatura hwmon | Provider read-only integrado na main | Expandir classes somente com semântica documentada e testes |
| Armazenamento Linux | Contadores procfs e espaço livre de caminho | Inventário de dispositivos/partições, controladores, NVMe e relação de volumes |
| Storage UEFI | Block I/O + Device Path + GPT na PR #63 | Não cobre rede, HID, GPU ou PCI/USB genérico; hardware físico pendente |
| PCI/PCIe genérico | IDs PCI de GPUs DRM; nós PCI em Device Path UEFI | Enumeração genérica, classes, subsystem/revision, topologia e binding |
| USB | Não demonstrado nos componentes auditados | Enumeração, interfaces, classes, driver binding e hotplug |
| Rede Ethernet/Wi-Fi | Não demonstrado como inventário HCIS | NIC PCI/USB, protocolo, driver/firmware, interface e validação de tráfego |
| Teclado/mouse/HID | Não demonstrado como inventário HCIS | Descoberta por bus/interface, stack de driver e teste funcional |
| Driver resolver | Não encontrado | Matriz por IDs/revisões/OS/kernel/ABI/firmware/dependências/licença |
| Instalação/rollback | Não encontrado | Transação autorizada via package manager/OS, recuperação e auditoria |
| Perfil de hardware | Parcial em model hub/NeuralInjector (PR #14) e BodyAwareness (main) | Identidade, versão, proveniência, revalidação e reconciliação |
| Agregação de telemetria | BodySurvey integrado na main | Não substituir inventário; consumir IDs/adapters normalizados |
| Autoridade de plataforma | BACKBONE especifica ownership H/S/N; UEFI Foundation em #63 | Implementação e gates de hardware/serviços permanecem em desenvolvimento |

## 5. Arquitetura de reutilização recomendada

1. **HCIS Discovery Adapters:** enumeram dispositivos e capacidades por plataforma/bus; começar com Linux hosted. UEFI permanece adapter separado.
2. **HCIS Inventory Contract:** normaliza identidade, bus, topology, class, source, timestamp, confidence e campos desconhecidos. Identidade de sessão/topologia é distinta de identidade persistente.
3. **HCIS Compatibility Resolver:** avalia dispositivo + OS + kernel/ABI + driver + firmware + dependências + licença. Estados: confirmed, candidate, unknown, incompatible, unsupported.
4. **HCIS Package/Recovery Coordinator:** fase posterior; prepara pacotes confiáveis e solicita operações somente pelo mecanismo autorizado do ambiente ativo.
5. **BACKBONE Operating Environment Manager / Hardware Service Domains:** mantêm lifecycle e execução de drivers conforme H/S/N.
6. **BA Core BodySurvey:** agrega telemetria query-only, preservando origem, status, unidade e relógio.
7. **BA Core BodyAwareness / SelfModel:** consome inventário/telemetria qualificados para caracterização e Shadow; não recebe autoridade de instalação/controle por observar.

### 5.1 Fronteiras invariantes

- Inventory != telemetry.
- Hardware/resource profile != driver compatibility.
- Driver package found != driver trusted.
- Driver installed != device initialized.
- Device initialized != functional validation.
- UEFI Block I/O inventory != generic PCI/USB inventory.
- GPU detected != compute backend operational.
- Device identity for one boot/session != permanent physical identity.
- BodySurvey != HCIS.
- HCIS resolver != OS package manager / driver loader.
- Read-only evidence != permission to install, reset, bind, detach or assign a device.

## 6. Primeiro incremento de engenharia — H0.1

O protótipo inicial de inventário Linux hosted, read-only, foi criado na PR #105:
- Branch: feature/ba-hcis-linux-inventory-h0.1
- HEAD validado: a2bd8f9abb18f1d601a3bc58d0942d047cbf53b9
- Arquivos: ba_core/src/linux_hardware_inventory.rs, ba_core/examples/linux_hardware_inventory_probe.rs, export Linux em ba_core/src/lib.rs e documentação em ba_core/README.md.
- Escopo: leitura allowlisted dos diretórios sysfs PCI e USB, IDs/classe/revisão/modalias/driver binding observado, relações device/interface USB e status por fonte/registro.
- CI BA Core run 45439955762: Rust 1.75.0 e stable passaram format, Clippy e testes; 199 testes de biblioteca + 4 de exemplo por toolchain.
- License Policy aprovada no mesmo HEAD.
- PR #105 está aberta, Draft, base main e não integrada.
- A validação física no Zyphon foi concluída posteriormente no exact HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa`; CI/fixtures e o teste físico comprovam apenas o escopo PCI/USB observado, não cobertura de todos os dispositivos.

Não começar pela instalação de drivers. O próximo gate é validar o inventário no host nomeado, comparando com lspci -nnk e lsusb, e registrar divergências sem ampliar permissões ou forçar identificação.

### 5.2 Atualização do protótipo e do estado de validação — 2026-11-24

A revisão do protótipo identificou que o primeiro validador de nomes USB aceitava separadores repetidos e sufixos de interface malformados. A PR #105 foi ampliada para validar a gramática de topologia USB (barramento, cadeia de portas, configuração e interface), os limites de device/function PCI e fixtures negativas para entradas malformadas.

- HEAD atual: `4be81bd1efa69c7a16f7784576a90101b780b4fa`.
- BA Core workflow `45443292851`: Rust 1.75.0 e stable passaram formatação, Clippy e testes; cada toolchain executou 199 testes de biblioteca + 4 de exemplo, sem falhas.
- License Policy passou no mesmo HEAD.
- PR #105 permanece aberta, Draft, base `main`, sem merge.
- Validação física no Zyphon concluída no exact HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa`: 39 registros de topologia (18 PCI e 21 USB device/interface), probe exit 0 e zero host writes, driver actions ou firmware actions.

O parser mais estrito é uma correção de qualidade do inventário, não uma expansão de autoridade. H0.1 continua read-only e não inclui instalação, binding, reset, firmware ou escrita no host.

1. Reusar os contratos de telemetria já integrados na main; não duplicá-los.
2. Revisar HardwareProfiler e NeuralInjector da PR #14, mas não criar dependência obrigatória enquanto a PR permanecer não integrada e mergeable=false.
3. Definir schema único de inventário para devices, bus/interface, IDs, driver binding, topologia, fonte, status e campos desconhecidos.
4. Mapear fontes read-only documentadas: sysfs PCI, sysfs USB, DRM, netdev e block devices. Não fazer varredura recursiva indiscriminada de sysfs.
5. Implementar leitura allowlisted; não chamar modprobe, package manager, ioctl de controle, reset ou escrita sysfs.
6. Testar fixtures: ausente, permissão negada, malformado, remoção durante leitura, IDs desconhecidos, múltiplos dispositivos/funções, symlink quebrado, hotplug e identidade ambígua.
7. Emitir estados identified, partial, unknown, unsupported e faulted; ausência não vira zero nem “compatível”.
8. Validar no Zyphon com log completo em ~/Downloads, sem modificar o host.

**Critério de saída H0.1:** enumeração PCI/USB read-only demonstrada no host nomeado; driver binding somente quando exposto; GPU sem duplicação entre caminhos PCI/DRM; identidade de sessão/topologia claramente rotulada; zero host writes; testes de fixtures e CI no SHA exato; distinção explícita entre fixture, QEMU e hardware físico.

### Bloqueios posteriores

- PR #14 precisa resolver o estado de merge e receber revisão do diff completo antes de ser usada como dependência.
- PR #63 só será consumida depois de interface de saída definida, preservando seu escopo firmware/storage.
- O estudo de rede do Zyphon foi encerrado após identificar o adaptador Wi-Fi USB Realtek `0BDA:B851`, interface `1-7:1.2`, driver in-tree `rtw89_8851bu` e firmware `rtw89/rtw8851b_fw-1.bin` fornecido por `linux-firmware-realtek 20261019-1`. As assinaturas dos arquivos de pacote em cache de `linux` e `linux-firmware-realtek` foram validadas como confiáveis pelo verificador v2. `wireless-regdb`, `iw`, `regulatory.db` e `regulatory.db.p7s` permanecem ausentes nas fontes examinadas; o kernel carregou seus certificados regulatórios incorporados, mas não encontrou o banco. A verificação PKCS#7 não foi executada por ausência dos arquivos. Nenhuma instalação ou recuperação será realizada como parte deste estudo encerrado.
- Instalação, firmware update, boot variables, kernel, device reset, detach/passthrough e cgroup enforcement estão fora de H0.1.

### 6.1 Validação física e proveniência de rede — 2026-11-24

A validação do protótipo H0.1 foi concluída no Zyphon usando exatamente o HEAD `4be81bd1efa69c7a16f7784576a90101b780b4fa`:

- O SHA obtido do repositório correspondeu ao SHA esperado.
- `cargo test --offline --all-targets`: 199 testes de biblioteca + 4 testes do exemplo; zero falhas.
- O probe de inventário terminou com exit 0 e capturou 39 registros: 18 PCI e 21 USB (dispositivos/interfaces USB, não 21 dispositivos físicos).
- As fontes PCI e USB estavam disponíveis; `host_writes=0`, `driver_actions=0`, `firmware_actions=0`.
- Adaptador Wi-Fi USB Realtek `0BDA:B851`, interface `1-7:1.2`, driver `rtw89_8851bu`; interface de rede UP e associação Wi-Fi observada no log do kernel. Ethernet PCI Realtek `10EC:8168`, driver `r8169`; interface DOWN/NO-CARRIER no instante da captura.
- A divergência de nome local para USB `0C45:8006` foi preservada como discrepância de base de nomes, sem sobrepor os descritores/HID observados pelo kernel.

A proveniência read-only subsequente fechou os componentes específicos deste host:

- Módulo `rtw89_8851bu`: in-tree, fornecido pelo pacote `linux 7.3.4.arch1-2`, com alias USB correspondente e dependência do módulo de família `rtw89_8851b`.
- O módulo `rtw89_8851b` declara `rtw89/rtw8851b_fw-1.bin`; arquivo resolvido e propriedade do Pacman confirmados em `linux-firmware-realtek 20261019-1`.
- Arquivos de pacote exatos e sidecars `.sig` de `linux` e `linux-firmware-realtek` estavam no cache local; a execução read-only do verificador v2 no Zyphon confirmou `VALIDSIG` + `TRUST_FULLY` para ambos, usando cópia temporária dos dados de confiança do Pacman. Isso autentica somente aqueles dois arquivos de pacote; não comprova integridade de todos os arquivos instalados nem valida a assinatura PKCS#7 de `regulatory.db`.
- `wireless-regdb` e `iw` não estão instalados; `regulatory.db` e `regulatory.db.p7s` não foram encontrados nos caminhos padrão examinados nem havia arquivo `wireless-regdb` no cache consultado. O kernel tem `CONFIG_CFG80211_REQUIRE_SIGNED_REGDB=y` e `CONFIG_CFG80211_USE_KERNEL_REGDB_KEYS=y`. O registro do boot confirma que o `cfg80211` carregou os certificados regulatórios `sforshee` e `wens`, mas falhou ao solicitar `regulatory.db` com erro `-2` (arquivo inexistente). Como os dois arquivos não estavam presentes, a validação PKCS#7 não foi executada; não classificar a assinatura como válida ou inválida. O Wi-Fi já havia associado com sucesso, o que não demonstra que a base regulatória seja dispensável nem que toda política de canais/potência esteja disponível.
- Nenhuma instalação, remoção, atualização de pacote, acesso à rede, operação de módulo, alteração de firmware ou configuração do host foi realizada nos diagnósticos.

Esta evidência fecha a validação física H0.1 para o inventário observado e a proveniência específica do adaptador. Não fecha H1 resolver, H2 cache confiável, H3 recuperação de rede ou H4 transação/rollback.

### 6.2 Encerramento do diagnóstico regulatório Wi-Fi — Zyphon — 2026-11-24

O estudo foi encerrado por decisão explícita do usuário após a coleta read-only abaixo. Não houve instalação, download, alteração de configuração, operação de driver, reinicialização ou mudança de estado do host.

**Captura do host — 2026-11-24, 19:10:51–19:12:14 (-03:00):**

- Kernel em execução: `7.3.4-arch1-2`.
- Configuração: `CONFIG_CFG80211_REQUIRE_SIGNED_REGDB=y` e `CONFIG_CFG80211_USE_KERNEL_REGDB_KEYS=y`.
- Estado de pacotes: `wireless-regdb` e `iw` ausentes; `keyutils 1.6.3-4` e `openssl 4.1.0-1` presentes.
- Ferramentas encontradas: `keyctl`, `openssl` e `modinfo`.
- Os caminhos consultados sob `/usr/lib/firmware` e `/lib/firmware` não continham `regulatory.db` nem `regulatory.db.p7s`.
- `modinfo cfg80211` identifica assinatura PKCS#7 do módulo e o signatário de build do kernel; isso é distinto da assinatura do banco regulatório.
- O boot log registra carregamento dos certificados X.509 incorporados de `sforshee` e `wens` para a base regulatória. Em seguida, registra falha ao solicitar `regulatory.db` com erro `-2` e a mensagem `failed to load regulatory.db`.
- `/sys/module/cfg80211` existe e `/proc/modules` mostra `cfg80211` em uso junto à pilha Realtek/mac80211.
- As tentativas de listar `.builtin_trusted_keys` e `.secondary_trusted_keys` falharam porque esses eram keyrings diferentes dos usados pelo caminho regulatório; essa falha não demonstra ausência dos certificados regulatórios.

**Correção de interpretação da cadeia de confiança:**

O código upstream de `cfg80211` cria o keyring dedicado `.builtin_regdb_keys`, carrega nele os certificados regulatórios incorporados quando `CONFIG_CFG80211_USE_KERNEL_REGDB_KEYS=y` e usa esse keyring para verificar `regulatory.db.p7s` sobre o conteúdo de `regulatory.db`. Referência de implementação: https://github.com/torvalds/linux/blob/master/net/wireless/reg.c. O registro de boot do Zyphon, independentemente da consulta incorreta aos keyrings genéricos, confirma o carregamento dos certificados regulatórios nomeados.

**Resultado e limites:**

- **Confirmado:** o pacote/banco regulatório está ausente nos locais e no estado de pacotes examinados; o kernel solicitou o banco e não o encontrou.
- **Confirmado:** os certificados regulatórios incorporados foram carregados pelo `cfg80211`.
- **Não executado:** validação criptográfica de `regulatory.db.p7s` e aceitação do banco pelo kernel. Sem os dois arquivos, não havia objeto para verificar.
- **Não concluído:** instalação ou recuperação de `wireless-regdb`/ `iw`; o usuário escolheu encerrar o diagnóstico, não realizar a recuperação.
- **Não inferir:** que a assinatura PKCS#7 seja inválida, que os certificados estejam ausentes ou que a associação Wi-Fi bem-sucedida prove cobertura regulatória completa.

**Classificação HCIS:** evidência host-specific de dependência regulatória ausente, associada ao inventário/proveniência já concluídos. O estudo local está **encerrado**; não é um defeito do driver Realtek e não autoriza instalação. A capacidade genérica de classificar dependências, proveniência, trust domain e resultado operacional continua como trabalho arquitetural do HCIS.

## 7. Conclusão

A main já contém contratos e providers de telemetria read-only, BodySurvey e BodyAwareness. A PR #14 oferece perfil de recursos e observação GPU via DRM; a PR #63 oferece inventário UEFI Block I/O e identidade de armazenamento dentro do escopo demonstrado.

**Não foi encontrado um HCIS funcional, inventário genérico completo PCI/USB, resolvedor de drivers/firmware ou instalador transacional.** A lacuna de inventário não deve ser confundida com ausência de telemetria.

A decisão correta é compor as capacidades existentes por contratos e ownership, não criar uma segunda pilha. O protótipo H0.1 de inventário Linux PCI/USB existe na PR #105 e passou CI/fixtures, além de validação física no Zyphon para o escopo PCI/USB observado. A PR permanece branch-only. A proveniência do driver/firmware de rede foi identificada; a ausência de `wireless-regdb` também foi confirmada. Atuação sobre drivers continua bloqueada até assinatura/confiança, compatibilidade, autorização e rollback serem demonstrados.
