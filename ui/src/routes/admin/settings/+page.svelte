<script lang="ts">
	import { onMount } from 'svelte';
	import { api, type SiteSettings } from '$lib/api';
	import Button from '$lib/components/ui/button.svelte';
	import Card from '$lib/components/ui/card.svelte';
	import Input from '$lib/components/ui/input.svelte';
	import Label from '$lib/components/ui/label.svelte';
	import Logo from '$lib/components/Logo.svelte';
	import { siteSettings, toast } from '$lib/stores';

	let siteName = $state('Weld');
	let allowSignups = $state(true);
	let allowedEmailDomain = $state('');
	let defaultGroup = $state('');
	let groupNames = $state<string[]>([]);
	let passwordMinLength = $state(8);
	let requireUpper = $state(false);
	let requireLower = $state(false);
	let requireDigit = $state(false);
	let requireSpecial = $state(false);
	let sessionTimeoutMinutes = $state(0);
	let smtpHost = $state('');
	let smtpPort = $state(587);
	let smtpUser = $state('');
	let smtpPass = $state('');
	let smtpPassSet = $state(false);
	let smtpFrom = $state('');
	let hasCustomLogo = $state(false);
	let logoBusy = $state(false);
	let loading = $state(true);
	let saving = $state(false);
	let error = $state('');
	let server = $state<any>(null);

	function fill(d: any) {
		siteName = d.site_name ?? 'Weld';
		allowSignups = d.allow_signups ?? true;
		allowedEmailDomain = d.allowed_email_domain ?? '';
		defaultGroup = d.default_group ?? '';
		passwordMinLength = d.password_min_length ?? 8;
		requireUpper = !!d.password_require_upper;
		requireLower = !!d.password_require_lower;
		requireDigit = !!d.password_require_digit;
		requireSpecial = !!d.password_require_special;
		sessionTimeoutMinutes = d.session_timeout_minutes ?? 0;
		smtpHost = d.smtp_host ?? '';
		smtpPort = d.smtp_port ?? 587;
		smtpUser = d.smtp_user ?? '';
		smtpPassSet = !!d.smtp_pass_set;
		smtpFrom = d.smtp_from ?? '';
		hasCustomLogo = !!d.has_custom_logo;
		server = d.server ?? null;
	}

	async function refreshPublic() {
		const st = await api.get<SiteSettings>('/api/settings').catch(() => null);
		if (st) siteSettings.set(st);
	}

	async function load() {
		try {
			const [d, g] = await Promise.all([
				api.get<any>('/api/admin/settings'),
				api.get<any>('/api/admin/groups').catch(() => ({ groups: [] }))
			]);
			fill(d);
			groupNames = (g.groups ?? []).map((x: any) => x.name);
		} catch (e) {
			error = String(e).replace(/^Error:\s*/, '');
		} finally {
			loading = false;
		}
	}
	onMount(load);

	async function save(e: Event) {
		e.preventDefault();
		error = '';
		saving = true;
		try {
			const d = await api.post<any>('/api/admin/settings', {
				site_name: siteName,
				allow_signups: allowSignups,
				allowed_email_domain: allowedEmailDomain,
				default_group: defaultGroup,
				password_min_length: passwordMinLength,
				password_require_upper: requireUpper,
				password_require_lower: requireLower,
				password_require_digit: requireDigit,
				password_require_special: requireSpecial,
				session_timeout_minutes: sessionTimeoutMinutes,
				smtp_host: smtpHost,
				smtp_port: smtpPort,
				smtp_user: smtpUser,
				smtp_pass: smtpPass,
				smtp_from: smtpFrom
			});
			smtpPass = '';
			fill(d);
			await refreshPublic();
			toast('Settings saved');
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		} finally {
			saving = false;
		}
	}

	async function uploadLogo(e: Event) {
		const input = e.target as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		error = '';
		logoBusy = true;
		try {
			const res = await fetch('/api/admin/settings/logo', {
				method: 'POST',
				credentials: 'same-origin',
				headers: { 'Content-Type': file.type || 'application/octet-stream' },
				body: file
			});
			if (!res.ok) {
				const data = await res.json().catch(() => ({}));
				throw new Error(typeof data.error === 'string' ? data.error : `Upload failed (${res.status})`);
			}
			hasCustomLogo = true;
			await refreshPublic();
			toast('Logo updated');
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		} finally {
			logoBusy = false;
		}
	}

	async function resetLogo() {
		error = '';
		logoBusy = true;
		try {
			await fetch('/api/admin/settings/logo', { method: 'DELETE', credentials: 'same-origin' });
			hasCustomLogo = false;
			await refreshPublic();
			toast('Logo reset to default');
		} catch (err) {
			error = String(err).replace(/^Error:\s*/, '');
		} finally {
			logoBusy = false;
		}
	}

	function downloadBackup() {
		const a = document.createElement('a');
		a.href = '/api/admin/backup';
		a.download = 'weld-backup.db';
		document.body.appendChild(a);
		a.click();
		a.remove();
	}

	function fmtBytes(n: number) {
		if (!n) return '0 B';
		const u = ['B', 'KB', 'MB', 'GB', 'TB'];
		let i = 0;
		let v = n;
		while (v >= 1024 && i < u.length - 1) {
			v /= 1024;
			i++;
		}
		return `${v.toFixed(i ? 1 : 0)} ${u[i]}`;
	}
</script>

<div class="space-y-6">
	<h1 class="text-2xl font-semibold tracking-tight">Admin settings</h1>
	{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
	{#if loading}
		<p class="text-sm text-muted-foreground">Loading…</p>
	{:else}
		<form class="space-y-6" onsubmit={save}>
			<Card class="py-5">
				<div class="space-y-4 px-6">
					<h2 class="text-base font-semibold">Branding</h2>
					<div class="flex flex-wrap items-end gap-6">
						<div class="rounded-lg border p-4"><Logo size={44} /></div>
						<div class="space-y-2">
							<Label for="logo-file">Logo image (SVG, PNG, JPEG, GIF or WebP, max 2 MB)</Label>
							<div class="flex items-center gap-2">
								<Input id="logo-file" type="file" accept="image/svg+xml,image/png,image/jpeg,image/gif,image/webp,image/x-icon" class="w-64" disabled={logoBusy} onchange={uploadLogo} />
								{#if hasCustomLogo}
									<Button type="button" variant="secondary" size="sm" onclick={resetLogo} disabled={logoBusy}>Reset to default</Button>
								{/if}
							</div>
							<p class="text-xs text-muted-foreground">
								{hasCustomLogo ? 'A custom logo is active.' : 'Using the built-in default logo.'}
							</p>
						</div>
					</div>
					<div class="max-w-sm space-y-2">
						<Label for="site-name">Site name</Label>
						<Input id="site-name" bind:value={siteName} placeholder="Weld" />
						<p class="text-xs text-muted-foreground">Shown next to the logo, in the page title and in password-reset mail.</p>
					</div>
				</div>
			</Card>

			<Card class="py-5">
				<div class="space-y-4 px-6">
					<h2 class="text-base font-semibold">Registration &amp; passwords</h2>
					<label class="flex items-center gap-2.5 text-sm">
						<input type="checkbox" bind:checked={allowSignups} class="h-4 w-4" style="accent-color: var(--primary)" />
						Allow self sign-up
					</label>
					<p class="-mt-2 text-xs text-muted-foreground">When off, only administrators can create accounts (the first account on a fresh instance is always allowed).</p>
					<div class="grid max-w-xl gap-4 sm:grid-cols-2">
						<div class="space-y-2">
							<Label for="allowed-domain">Allowed sign-up email domain</Label>
							<Input id="allowed-domain" bind:value={allowedEmailDomain} placeholder="Any domain (e.g. example.com or *.example.com)" />
						</div>
						<div class="space-y-2">
							<Label for="default-group">Default group for new users</Label>
							<Input id="default-group" bind:value={defaultGroup} placeholder="(none)" list="group-names" />
							<datalist id="group-names">
								{#each groupNames as g (g)}<option value={g}></option>{/each}
							</datalist>
						</div>
						<div class="space-y-2">
							<Label for="pw-min">Minimum password length</Label>
							<Input id="pw-min" type="number" min="4" max="256" bind:value={passwordMinLength} />
						</div>
						<div class="space-y-2">
							<Label for="session-timeout">Session timeout (minutes, 0 = never)</Label>
							<Input id="session-timeout" type="number" min="0" bind:value={sessionTimeoutMinutes} />
						</div>
					</div>
					<div class="flex flex-wrap gap-x-6 gap-y-2 text-sm">
						<label class="flex items-center gap-2"><input type="checkbox" bind:checked={requireUpper} class="h-4 w-4" style="accent-color: var(--primary)" /> Must contain uppercase</label>
						<label class="flex items-center gap-2"><input type="checkbox" bind:checked={requireLower} class="h-4 w-4" style="accent-color: var(--primary)" /> Must contain lowercase</label>
						<label class="flex items-center gap-2"><input type="checkbox" bind:checked={requireDigit} class="h-4 w-4" style="accent-color: var(--primary)" /> Must contain digit</label>
						<label class="flex items-center gap-2"><input type="checkbox" bind:checked={requireSpecial} class="h-4 w-4" style="accent-color: var(--primary)" /> Must contain special character</label>
					</div>
				</div>
			</Card>

			<Card class="py-5">
				<div class="space-y-4 px-6">
					<h2 class="text-base font-semibold">Email (SMTP)</h2>
					<p class="text-xs text-muted-foreground">Used for password-reset mail. A host set here overrides the WELD_SMTP_* environment variables. Leave the password blank to keep the current one{smtpPassSet ? ' (a password is currently stored)' : ''}.</p>
					<div class="grid max-w-xl gap-4 sm:grid-cols-2">
						<div class="space-y-2">
							<Label for="smtp-host">SMTP host</Label>
							<Input id="smtp-host" bind:value={smtpHost} placeholder="(not configured)" />
						</div>
						<div class="space-y-2">
							<Label for="smtp-port">SMTP port</Label>
							<Input id="smtp-port" type="number" min="1" max="65535" bind:value={smtpPort} />
						</div>
						<div class="space-y-2">
							<Label for="smtp-user">SMTP username</Label>
							<Input id="smtp-user" bind:value={smtpUser} autocomplete="off" />
						</div>
						<div class="space-y-2">
							<Label for="smtp-pass">SMTP password</Label>
							<Input id="smtp-pass" type="password" bind:value={smtpPass} placeholder={smtpPassSet ? '•••••••• (stored)' : ''} autocomplete="new-password" />
						</div>
						<div class="space-y-2">
							<Label for="smtp-from">From address</Label>
							<Input id="smtp-from" bind:value={smtpFrom} placeholder="weld@localhost" />
						</div>
					</div>
				</div>
			</Card>

			<Button type="submit" disabled={saving}>{saving ? 'Saving…' : 'Save settings'}</Button>
		</form>

		<Card class="py-5">
			<div class="space-y-4 px-6">
				<h2 class="text-base font-semibold">Server information</h2>
				{#if server}
					<dl class="grid max-w-xl grid-cols-[180px_1fr] gap-y-2 text-sm">
						<dt class="text-muted-foreground">Version</dt><dd>{server.version}</dd>
						<dt class="text-muted-foreground">Users</dt><dd>{server.users}</dd>
						<dt class="text-muted-foreground">Projects</dt><dd>{server.projects}</dd>
						<dt class="text-muted-foreground">Data directory</dt><dd class="break-all">{server.data_dir}</dd>
						<dt class="text-muted-foreground">Storage used</dt><dd>{fmtBytes(server.storage_bytes)}</dd>
						<dt class="text-muted-foreground">Git</dt><dd>{server.git_version}</dd>
						<dt class="text-muted-foreground">SSH host key SHA-256</dt><dd class="break-all text-xs">{server.ssh_host_key_sha256 || '—'}</dd>
					</dl>
				{/if}
				<div>
					<Button type="button" variant="secondary" onclick={downloadBackup}>Download database backup</Button>
					<p class="mt-2 text-xs text-muted-foreground">Downloads a consistent SQLite snapshot of the database (does not include repository files).</p>
				</div>
			</div>
		</Card>
	{/if}
</div>
