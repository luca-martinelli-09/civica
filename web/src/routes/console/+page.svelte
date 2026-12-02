<script lang="ts">
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Console della piattaforma: enti, stato, accessi di supporto con motivo. */
	let operator = $state<Schemas['OperatorMe'] | null>(null);
	let checked = $state(false);
	let error = $state<string | null>(null);
	const fail = (e: unknown) =>
		(error =
			e instanceof ApiError
				? [e.message, e.detail].filter(Boolean).join(' · ')
				: m.error_internal());
	$effect(() => {
		api<Schemas['OperatorMe']>('/platform/me')
			.then((o) => (operator = o))
			.catch(() => (operator = null))
			.finally(() => (checked = true));
	});

	let login = $state({ email: '', password: '' });
	async function signIn(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		try {
			operator = await api<Schemas['OperatorMe']>('/platform/login', {
				method: 'POST',
				body: login satisfies Schemas['OperatorLogin']
			});
		} catch (err) {
			fail(err);
		}
	}
	async function signOut() {
		await api('/platform/logout', { method: 'POST' });
		operator = null;
	}

	let q = $state('');
	let tenants = $state<Schemas['PlatformTenant'][]>([]);
	let timer: ReturnType<typeof setTimeout> | undefined;
	$effect(() => {
		if (!operator) return;
		const query = q.trim();
		clearTimeout(timer);
		timer = setTimeout(() => {
			api<Schemas['PlatformTenant'][]>(
				`/platform/tenants${query ? `?q=${encodeURIComponent(query)}` : ''}`
			)
				.then((t) => (tenants = t))
				.catch(fail);
		}, 250);
	});
	const when = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	const statuses: Record<string, () => string> = {
		active: m.console_status_active,
		inactive: m.console_status_inactive
	};
	async function setStatus(t: Schemas['PlatformTenant'], status: string) {
		error = null;
		try {
			await api(`/platform/tenants/${t.id}/status`, {
				method: 'POST',
				body: { status } satisfies Schemas['TenantStatusInput']
			});
			tenants = tenants.map((x) => (x.id === t.id ? { ...x, status } : x));
		} catch (e) {
			fail(e);
		}
	}

	let open = $state(false);
	let target = $state<Schemas['PlatformTenant'] | null>(null);
	let accounts = $state<Schemas['TenantAccount'][]>([]);
	let support = $state({ account: '', reason: '', minutes: 15 });
	async function startSupport(t: Schemas['PlatformTenant']) {
		target = t;
		accounts = await api<Schemas['TenantAccount'][]>(`/platform/tenants/${t.id}/accounts`);
		support = { account: accounts[0]?.id ?? '', reason: '', minutes: 15 };
		open = true;
	}
	async function enter() {
		const link = await api<Schemas['SupportLink']>(`/platform/tenants/${target!.id}/support`, {
			method: 'POST',
			body: {
				account_id: support.account,
				reason: support.reason,
				minutes: support.minutes
			} satisfies Schemas['SupportInput']
		});
		window.open(link.url, '_blank', 'noopener');
	}

	let failures = $state<Schemas['LoginFailures'] | null>(null);
	$effect(() => {
		if (operator)
			api<Schemas['LoginFailures']>('/platform/login-failures?hours=24')
				.then((f) => (failures = f))
				.catch(fail);
	});
	const time = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'short' });

	let recoveries = $state<Schemas['AccessRecovery'][]>([]);
	const loadRecoveries = () =>
		api<Schemas['AccessRecovery'][]>('/platform/recoveries')
			.then((r) => (recoveries = r))
			.catch(fail);
	$effect(() => {
		if (operator) loadRecoveries();
	});
	const blankRecovery = (): Schemas['AccessRecoveryInput'] => ({
		representative_name: '',
		representative_tax_code: '',
		document_checked: false,
		minutes: '',
		new_admin_first_name: '',
		new_admin_last_name: '',
		new_admin_email: '',
		wait_days: 7
	});
	let recoveryOpen = $state(false);
	let recovery = $state(blankRecovery());
	function startRecovery(t: Schemas['PlatformTenant']) {
		target = t;
		recovery = blankRecovery();
		recoveryOpen = true;
	}
	async function openRecovery() {
		await api(`/platform/tenants/${target!.id}/recovery`, { method: 'POST', body: recovery });
		await loadRecoveries();
	}
	async function completeRecovery(r: Schemas['AccessRecovery']) {
		error = null;
		try {
			await api(`/platform/recoveries/${r.id}/complete`, { method: 'POST' });
			await loadRecoveries();
		} catch (e) {
			fail(e);
		}
	}
	const recoveryState = (r: Schemas['AccessRecovery']) =>
		r.completed_at
			? m.arec_completed()
			: r.objected_at
				? m.arec_objected()
				: new Date(r.wait_until) > new Date()
					? m.arec_waiting({ date: when(r.wait_until) })
					: m.arec_ready();
</script>

<svelte:head><title>{m.console_title()}</title></svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-5xl items-center justify-between gap-2 px-4 py-3">
			<span class="font-[650]">{m.console_title()}</span>
			{#if operator}
				<span class="flex items-center gap-2 text-sm text-muted-foreground">
					{operator.name}
					<Button size="sm" variant="ghost" onclick={signOut}>{m.logout()}</Button>
				</span>
			{/if}
		</div>
	</header>
	<main class="mx-auto flex max-w-5xl flex-col gap-6 px-4 py-6">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if checked && !operator}
			<Card.Root class="mx-auto w-full max-w-sm">
				<Card.Header>
					<Card.Title><h1>{m.console_login()}</h1></Card.Title>
					<Card.Description>{m.console_login_hint()}</Card.Description>
				</Card.Header>
				<Card.Content>
					<form class="flex flex-col gap-4" onsubmit={signIn}>
						<Field.Field>
							<Field.FieldLabel for="op-email">{m.login_email()}</Field.FieldLabel>
							<Input
								id="op-email"
								type="email"
								autocomplete="username"
								required
								bind:value={login.email}
							/>
						</Field.Field>
						<Field.Field>
							<Field.FieldLabel for="op-password">{m.login_password()}</Field.FieldLabel>
							<Input
								id="op-password"
								type="password"
								autocomplete="current-password"
								required
								bind:value={login.password}
							/>
						</Field.Field>
						<Button type="submit">{m.console_enter()}</Button>
					</form>
				</Card.Content>
			</Card.Root>
		{:else if operator}
			<Field.Field class="max-w-sm">
				<Field.FieldLabel for="op-q">{m.console_search()}</Field.FieldLabel>
				<Input id="op-q" type="search" bind:value={q} />
			</Field.Field>
			<Card.Root class="py-0">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>{m.console_tenant()}</Table.Head>
							<Table.Head>{m.console_created()}</Table.Head>
							<Table.Head>{m.console_status()}</Table.Head>
							<Table.Head><span class="sr-only">{m.console_support()}</span></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each tenants as t (t.id)}
							<Table.Row>
								<Table.Cell>
									<span class="block font-medium">{t.name}</span>
									<span class="text-xs text-muted-foreground">{t.slug}</span>
								</Table.Cell>
								<Table.Cell>{when(t.created_at)}</Table.Cell>
								<Table.Cell>
									<Choice
										class="w-40"
										size="sm"
										aria-label={m.console_status()}
										items={['active', 'inactive'].map((s) => ({
											value: s,
											label: statuses[s]()
										}))}
										value={t.status}
										onchange={(v) => setStatus(t, v)}
									/>
								</Table.Cell>
								<Table.Cell class="text-right">
									{#if t.support_accesses > 0}
										<Badge variant="outline"
											>{m.console_accesses({ count: t.support_accesses })}</Badge
										>
									{/if}
									<Button size="sm" variant="outline" onclick={() => startSupport(t)}>
										<ExternalLinkIcon data-icon="inline-start" />
										{m.console_support()}
									</Button>
									<Button size="sm" variant="ghost" onclick={() => startRecovery(t)}>
										<KeyRoundIcon data-icon="inline-start" />
										{m.arec_open()}
									</Button>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</Card.Root>
			{#if failures}
				<Card.Root>
					<Card.Header>
						<Card.Title><h2>{m.failures_title()}</h2></Card.Title>
						<Card.Description>{m.failures_hint({ total: failures.total })}</Card.Description>
					</Card.Header>
					{#if failures.total}
						<Card.Content class="grid gap-6 px-0 lg:grid-cols-2">
							<Table.Root>
								<Table.Header>
									<Table.Row>
										<Table.Head>{m.failures_ip()}</Table.Head>
										<Table.Head class="text-right">{m.failures_count()}</Table.Head>
										<Table.Head class="text-right">{m.failures_tenants()}</Table.Head>
										<Table.Head>{m.failures_last()}</Table.Head>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each failures.by_ip as f (f.ip)}
										<Table.Row>
											<Table.Cell class="font-mono text-xs">
												{f.ip}
												{#if f.alert}<Badge variant="destructive">{m.failures_spray()}</Badge>{/if}
											</Table.Cell>
											<Table.Cell class="text-right tabular-nums">{f.failures}</Table.Cell>
											<Table.Cell class="text-right tabular-nums">{f.tenants}</Table.Cell>
											<Table.Cell>{time(f.last_at)}</Table.Cell>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
							<Table.Root>
								<Table.Header>
									<Table.Row>
										<Table.Head>{m.console_tenant()}</Table.Head>
										<Table.Head class="text-right">{m.failures_count()}</Table.Head>
										<Table.Head class="text-right">{m.failures_accounts()}</Table.Head>
										<Table.Head>{m.failures_last()}</Table.Head>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each failures.by_tenant as f (f.slug)}
										<Table.Row>
											<Table.Cell>
												{f.name}
												{#if f.alert}<Badge variant="destructive">{m.failures_many()}</Badge>{/if}
											</Table.Cell>
											<Table.Cell class="text-right tabular-nums">{f.failures}</Table.Cell>
											<Table.Cell class="text-right tabular-nums">{f.accounts}</Table.Cell>
											<Table.Cell>{time(f.last_at)}</Table.Cell>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</Card.Content>
					{/if}
				</Card.Root>
			{/if}
			{#if recoveries.length}
				<Card.Root>
					<Card.Header>
						<Card.Title><h2>{m.arec_list()}</h2></Card.Title>
						<Card.Description>{m.arec_list_hint()}</Card.Description>
					</Card.Header>
					<Card.Content class="px-0">
						<Table.Root>
							<Table.Body>
								{#each recoveries as r (r.id)}
									<Table.Row>
										<Table.Cell>
											<span class="block font-medium">{r.tenant_name}</span>
											<span class="text-xs text-muted-foreground"
												>{r.representative_name} → {r.new_admin_email}</span
											>
										</Table.Cell>
										<Table.Cell>{when(r.opened_at)}</Table.Cell>
										<Table.Cell>{m.arec_notified({ count: r.notified })}</Table.Cell>
										<Table.Cell>
											<Badge variant={r.objected_at ? 'destructive' : 'outline'}
												>{recoveryState(r)}</Badge
											>
										</Table.Cell>
										<Table.Cell class="text-right">
											{#if !r.completed_at && !r.objected_at}
												<Button
													size="sm"
													disabled={new Date(r.wait_until) > new Date()}
													onclick={() => completeRecovery(r)}>{m.arec_complete()}</Button
												>
											{/if}
										</Table.Cell>
									</Table.Row>
								{/each}
							</Table.Body>
						</Table.Root>
					</Card.Content>
				</Card.Root>
			{/if}
		{/if}
	</main>
</div>

<FormDialog
	bind:open
	title={m.console_support_title({ name: target?.name ?? '' })}
	description={m.console_support_hint()}
	onsubmit={enter}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="sp-account">{m.console_as()}</Field.FieldLabel>
			<SearchChoice
				id="sp-account"
				clearable={false}
				items={accounts.map((a) => ({
					value: a.id,
					label: a.name,
					hint: [a.email, a.roles.join(', ')].filter(Boolean).join(' · ')
				}))}
				bind:value={support.account}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="sp-reason">{m.console_reason()}</Field.FieldLabel>
			<Textarea id="sp-reason" rows={3} required minlength={10} bind:value={support.reason} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="sp-minutes">{m.console_minutes()}</Field.FieldLabel>
			<Input id="sp-minutes" type="number" min="5" max="60" bind:value={support.minutes} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={recoveryOpen}
	title={m.arec_title({ name: target?.name ?? '' })}
	description={m.arec_hint()}
	onsubmit={openRecovery}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rc-rep">{m.arec_representative()}</Field.FieldLabel>
				<Input id="rc-rep" required bind:value={recovery.representative_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rc-cf">{m.arec_tax_code()}</Field.FieldLabel>
				<Input
					id="rc-cf"
					required
					minlength={16}
					maxlength={16}
					bind:value={recovery.representative_tax_code}
				/>
			</Field.Field>
		</div>
		<Field.Field orientation="horizontal">
			<Checkbox id="rc-doc" bind:checked={recovery.document_checked} />
			<Field.FieldLabel for="rc-doc">{m.arec_document()}</Field.FieldLabel>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rc-min">{m.arec_minutes()}</Field.FieldLabel>
			<Textarea id="rc-min" rows={3} required minlength={20} bind:value={recovery.minutes} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rc-first">{m.arec_first_name()}</Field.FieldLabel>
				<Input id="rc-first" required bind:value={recovery.new_admin_first_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rc-last">{m.arec_last_name()}</Field.FieldLabel>
				<Input id="rc-last" required bind:value={recovery.new_admin_last_name} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="rc-email">{m.arec_email()}</Field.FieldLabel>
			<Input id="rc-email" type="email" required bind:value={recovery.new_admin_email} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rc-wait">{m.arec_wait()}</Field.FieldLabel>
			<Input id="rc-wait" type="number" min="3" max="30" bind:value={recovery.wait_days} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
