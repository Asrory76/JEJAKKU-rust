import 'package:flutter/material.dart';

import '../../core/constants/app_colors.dart';
import '../../services/api_service.dart';
import '../home/home_screen.dart';
import 'register_screen.dart';

class LoginPage extends StatefulWidget {
  const LoginPage({super.key});

  @override
  State<LoginPage> createState() => _LoginPageState();
}

class _LoginPageState extends State<LoginPage> {
  final TextEditingController usernameController = TextEditingController(
    text: 'aryacahyo',
  );

  final TextEditingController passwordController = TextEditingController(
    text: 'password123',
  );

  bool showPassword = false;
  bool isLoading = false;

  @override
  void dispose() {
    usernameController.dispose();
    passwordController.dispose();
    super.dispose();
  }

  Future<void> _handleLogin() async {
    final username = usernameController.text.trim();
    final password = passwordController.text;

    if (username.isEmpty || password.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Masukkan username dan password.')),
      );
      return;
    }

    setState(() => isLoading = true);

    try {
      final res = await ApiService.login(
        username: username,
        password: password,
      );

      if (mounted) {
        final userName = res['user']?['name'] ?? username;
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text('Login berhasil! Selamat datang, $userName.'),
            backgroundColor: AppColors.primary,
          ),
        );

        Navigator.pushReplacement(
          context,
          MaterialPageRoute(builder: (context) => const HomePage()),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(e.toString().replaceAll('Exception: ', '')),
            backgroundColor: AppColors.danger,
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() => isLoading = false);
      }
    }
  }

  void _showServerConfigDialog() {
    final TextEditingController urlController = TextEditingController(
      text: ApiService.baseUrl,
    );
    bool isLocal = ApiService.useLocalDatabase;

    showDialog(
      context: context,
      builder: (ctx) {
        return StatefulBuilder(
          builder: (context, setDialogState) {
            return AlertDialog(
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(16),
              ),
              title: const Row(
                children: [
                  Icon(Icons.storage_rounded, color: AppColors.primary),
                  SizedBox(width: 8),
                  Text('Sumber Database & API', style: TextStyle(fontSize: 18)),
                ],
              ),
              content: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        color: isLocal
                            ? AppColors.primary.withValues(alpha: 0.08)
                            : Colors.grey.shade100,
                        borderRadius: BorderRadius.circular(AppRadii.md),
                        border: Border.all(
                          color: isLocal
                              ? AppColors.primary
                              : Colors.grey.shade300,
                          width: 1.5,
                        ),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            mainAxisAlignment: MainAxisAlignment.spaceBetween,
                            children: [
                              const Expanded(
                                child: Text(
                                  'Mode Database HP (Offline)',
                                  style: TextStyle(
                                    fontWeight: FontWeight.bold,
                                    fontSize: 13,
                                  ),
                                ),
                              ),
                              Switch(
                                value: isLocal,
                                activeTrackColor: AppColors.primary,
                                onChanged: (val) {
                                  setDialogState(() => isLocal = val);
                                },
                              ),
                            ],
                          ),
                          const SizedBox(height: 4),
                          Text(
                            isLocal
                                ? 'Database tersimpan langsung di perangkat untuk pengujian mandiri tanpa server.'
                                : 'Menggunakan server backend eksternal untuk menerima telemetri langsung dari ESP32.',
                            style: TextStyle(
                              fontSize: 11.5,
                              color: isLocal
                                  ? AppColors.primaryDark
                                  : AppColors.textSecondary,
                            ),
                          ),
                        ],
                      ),
                    ),

                    if (!isLocal) ...[
                      const SizedBox(height: 16),
                      const Text(
                        'URL Backend Eksternal:',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.bold,
                          color: AppColors.textPrimary,
                        ),
                      ),
                      const SizedBox(height: 8),
                      TextField(
                        controller: urlController,
                        decoration: InputDecoration(
                          labelText: 'Base URL Backend',
                          hintText: 'https://jejakku-rust-f221326a2a39.herokuapp.com',
                          border: OutlineInputBorder(
                            borderRadius: BorderRadius.circular(AppRadii.md),
                          ),
                        ),
                      ),
                      const SizedBox(height: 12),
                      const Text(
                        'Pilihan Cepat (Preset):',
                        style: TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.bold,
                          color: AppColors.textSecondary,
                        ),
                      ),
                      const SizedBox(height: 6),
                      _buildPresetTile(
                        title: 'Cloud Heroku (Rekomendasi)',
                        subtitle: 'https://jejakku-rust-f221326a2a39.herokuapp.com (Online 24/7)',
                        url: 'https://jejakku-rust-f221326a2a39.herokuapp.com',
                        onSelect: (val) {
                          setDialogState(() => urlController.text = val);
                        },
                      ),
                      const SizedBox(height: 4),
                      _buildPresetTile(
                        title: 'HP Fisik via USB (adb reverse)',
                        subtitle: 'http://localhost:3000 (Pastikan adb reverse aktif)',
                        url: 'http://localhost:3000',
                        onSelect: (val) {
                          setDialogState(() => urlController.text = val);
                        },
                      ),
                      const SizedBox(height: 4),
                      _buildPresetTile(
                        title: 'HP Fisik via Wi-Fi Laptop',
                        subtitle: 'http://192.168.100.162:3000 (Satu jaringan Wi-Fi)',
                        url: 'http://192.168.100.162:3000',
                        onSelect: (val) {
                          setDialogState(() => urlController.text = val);
                        },
                      ),
                      const SizedBox(height: 4),
                      _buildPresetTile(
                        title: 'Android Emulator (AVD)',
                        subtitle: 'http://10.0.2.2:3000 (Hanya untuk emulator PC)',
                        url: 'http://10.0.2.2:3000',
                        onSelect: (val) {
                          setDialogState(() => urlController.text = val);
                        },
                      ),
                    ],
                  ],
                ),
              ),
              actions: [
                TextButton(
                  onPressed: () => Navigator.pop(context),
                  child: const Text('Batal'),
                ),
                ElevatedButton(
                  style: ElevatedButton.styleFrom(
                    backgroundColor: AppColors.primary,
                    foregroundColor: Colors.white,
                  ),
                  onPressed: () {
                    final newUrl = urlController.text.trim();
                    setState(() {
                      ApiService.useLocalDatabase = isLocal;
                      if (newUrl.isNotEmpty) {
                        ApiService.baseUrl = newUrl;
                      }
                    });
                    Navigator.pop(context);
                    ScaffoldMessenger.of(context).showSnackBar(
                      SnackBar(
                        content: Text(
                          isLocal
                              ? 'Mode Database Lokal HP Aktif (Siap Presentasi)'
                              : 'URL backend diubah ke: $newUrl',
                        ),
                        backgroundColor: AppColors.primary,
                      ),
                    );
                  },
                  child: const Text('Simpan'),
                ),
              ],
            );
          },
        );
      },
    );
  }

  void _showPasswordHelpDialog() {
    final resetUserCtrl =
        TextEditingController(text: usernameController.text.trim());
    final newPassCtrl = TextEditingController();

    showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(AppRadii.lg),
        ),
        title: const Text(
          'Pemulihan Akses Akun',
          style: TextStyle(fontWeight: FontWeight.bold, fontSize: 18),
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              ApiService.useLocalDatabase
                  ? 'Atur ulang password akun pada penyimpanan lokal perangkat ini:'
                  : 'Untuk akun demo server, gunakan kredensial bawaan atau isi ulang otomatis ke formulir masuk.',
              style: const TextStyle(
                fontSize: 13,
                color: AppColors.textSecondary,
                height: 1.4,
              ),
            ),
            if (ApiService.useLocalDatabase) ...[
              const SizedBox(height: 14),
              TextField(
                controller: resetUserCtrl,
                decoration: const InputDecoration(
                  labelText: 'Username',
                  prefixIcon: Icon(Icons.person_outline_rounded),
                ),
              ),
              const SizedBox(height: 10),
              TextField(
                controller: newPassCtrl,
                obscureText: true,
                decoration: const InputDecoration(
                  labelText: 'Password Baru (min. 6 karakter)',
                  prefixIcon: Icon(Icons.lock_reset_rounded),
                ),
              ),
            ] else ...[
              const SizedBox(height: 12),
              Container(
                width: double.infinity,
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: AppColors.primaryLight,
                  borderRadius: BorderRadius.circular(AppRadii.md),
                ),
                child: const Text(
                  'Akun bawaan: aryacahyo\nPassword bawaan: password123',
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w700,
                    color: AppColors.primaryDark,
                    height: 1.45,
                  ),
                ),
              ),
            ],
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: const Text('Batal'),
          ),
          ElevatedButton(
            onPressed: () {
              if (ApiService.useLocalDatabase) {
                if (newPassCtrl.text.length < 6) {
                  ScaffoldMessenger.of(context).showSnackBar(
                    const SnackBar(
                      content: Text('Password baru minimal 6 karakter.'),
                      backgroundColor: AppColors.danger,
                    ),
                  );
                  return;
                }
                final updated = ApiService.resetLocalPassword(
                  username: resetUserCtrl.text,
                  newPassword: newPassCtrl.text,
                );
                Navigator.pop(ctx);
                ScaffoldMessenger.of(context).showSnackBar(
                  SnackBar(
                    content: Text(
                      updated
                          ? 'Password lokal berhasil diperbarui. Silakan masuk.'
                          : 'Username tidak ditemukan di database lokal.',
                    ),
                    backgroundColor:
                        updated ? AppColors.primary : AppColors.danger,
                  ),
                );
                if (updated) {
                  setState(() {
                    usernameController.text = resetUserCtrl.text.trim();
                    passwordController.text = newPassCtrl.text;
                  });
                }
              } else {
                setState(() {
                  usernameController.text = 'aryacahyo';
                  passwordController.text = 'password123';
                });
                Navigator.pop(ctx);
                ScaffoldMessenger.of(context).showSnackBar(
                  const SnackBar(
                    content: Text('Kredensial akun demo telah diisi.'),
                    backgroundColor: AppColors.primary,
                  ),
                );
              }
            },
            child: Text(
              ApiService.useLocalDatabase
                  ? 'Simpan Password'
                  : 'Isi Akun Demo',
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildPresetTile({
    required String title,
    required String subtitle,
    required String url,
    required ValueChanged<String> onSelect,
  }) {
    return InkWell(
      onTap: () => onSelect(url),
      borderRadius: BorderRadius.circular(8),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        decoration: BoxDecoration(
          border: Border.all(color: Colors.grey.shade300),
          borderRadius: BorderRadius.circular(8),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              title,
              style: const TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w600,
                color: AppColors.textPrimary,
              ),
            ),
            const SizedBox(height: 2),
            Text(
              subtitle,
              style: const TextStyle(fontSize: 10, color: AppColors.textSecondary),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: AppColors.background,
      appBar: AppBar(
        backgroundColor: Colors.transparent,
        elevation: 0,
        actions: [
          IconButton(
            icon: const Icon(Icons.settings_outlined, color: AppColors.primary),
            tooltip: 'Konfigurasi Server API',
            onPressed: _showServerConfigDialog,
          ),
        ],
      ),
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.symmetric(horizontal: 24),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 440),
              child: Column(
                children: [
                  const SizedBox(height: 10),
                  Container(
                    width: 112,
                    height: 112,
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(AppRadii.xl),
                      boxShadow: [
                        BoxShadow(
                          color: AppColors.primary.withValues(alpha: 0.24),
                          blurRadius: 20,
                          offset: const Offset(0, 8),
                        ),
                      ],
                    ),
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(AppRadii.xl),
                      child: Image.asset(
                        'assets/images/logo.png',
                        fit: BoxFit.cover,
                      ),
                    ),
                  ),
                  const SizedBox(height: 22),
                  const Text(
                    'JEJAKKU',
                    style: TextStyle(
                      fontSize: 30,
                      fontWeight: FontWeight.bold,
                      color: AppColors.textPrimary,
                    ),
                  ),
                  const SizedBox(height: 6),
                  const Text(
                    'Pantau posisi dan keamanan kendaraan secara real-time',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 13,
                      color: AppColors.textSecondary,
                    ),
                  ),
                  const SizedBox(height: 26),
                  Container(
                    width: double.infinity,
                    padding: const EdgeInsets.all(22),
                    decoration: BoxDecoration(
                      color: Colors.white,
                      borderRadius: BorderRadius.circular(AppRadii.lg),
                      boxShadow: [
                        BoxShadow(
                          color: Colors.black.withValues(alpha: 0.04),
                          blurRadius: 18,
                          offset: const Offset(0, 8),
                        ),
                      ],
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        const Text(
                          'Selamat Datang',
                          style: TextStyle(
                            fontSize: 20,
                            fontWeight: FontWeight.bold,
                            color: AppColors.textPrimary,
                          ),
                        ),
                        const SizedBox(height: 6),
                        const Text(
                          'Masuk untuk memantau armada Anda',
                          style: TextStyle(
                            fontSize: 12.5,
                            color: AppColors.textSecondary,
                          ),
                        ),
                        const SizedBox(height: 20),
                        const Text(
                          'Username',
                          style: TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w600,
                            color: AppColors.textPrimary,
                          ),
                        ),
                        const SizedBox(height: 7),
                        TextField(
                          controller: usernameController,
                          decoration: const InputDecoration(
                            hintText: 'Masukkan username',
                            prefixIcon: Icon(
                              Icons.person_outline_rounded,
                              color: AppColors.textMuted,
                            ),
                          ),
                        ),
                        const SizedBox(height: 16),
                        const Text(
                          'Password',
                          style: TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w600,
                            color: AppColors.textPrimary,
                          ),
                        ),
                        const SizedBox(height: 7),
                        TextField(
                          controller: passwordController,
                          obscureText: !showPassword,
                          decoration: InputDecoration(
                            hintText: 'Masukkan password',
                            prefixIcon: const Icon(
                              Icons.lock_outline_rounded,
                              color: AppColors.textMuted,
                            ),
                            suffixIcon: IconButton(
                              onPressed: () {
                                setState(() {
                                  showPassword = !showPassword;
                                });
                              },
                              tooltip: showPassword
                                  ? 'Sembunyikan password'
                                  : 'Tampilkan password',
                              icon: Icon(
                                showPassword
                                    ? Icons.visibility_outlined
                                    : Icons.visibility_off_outlined,
                                color: AppColors.textMuted,
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(height: 8),
                        Align(
                          alignment: Alignment.centerRight,
                          child: TextButton(
                            onPressed: _showPasswordHelpDialog,
                            child: const Text(
                              'Lupa password?',
                              style: TextStyle(
                                color: AppColors.primaryDark,
                                fontSize: 13,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(height: 8),
                        SizedBox(
                          width: double.infinity,
                          height: 50,
                          child: ElevatedButton(
                            onPressed: isLoading ? null : _handleLogin,
                            child: isLoading
                                ? const SizedBox(
                                    width: 22,
                                    height: 22,
                                    child: CircularProgressIndicator(
                                      color: Colors.white,
                                      strokeWidth: 2.5,
                                    ),
                                  )
                                : const Text(
                                    'Masuk ke Aplikasi',
                                    style: TextStyle(
                                      fontSize: 15,
                                      fontWeight: FontWeight.bold,
                                    ),
                                  ),
                          ),
                        ),
                        const SizedBox(height: 18),
                        Center(
                          child: Wrap(
                            alignment: WrapAlignment.center,
                            crossAxisAlignment: WrapCrossAlignment.center,
                            spacing: 4,
                            children: [
                              const Text(
                                'Belum punya akun?',
                                style: TextStyle(
                                  color: AppColors.textSecondary,
                                  fontSize: 12.5,
                                ),
                              ),
                              TextButton(
                                onPressed: () async {
                                  final registeredUser =
                                      await Navigator.push<String>(
                                    context,
                                    MaterialPageRoute<String>(
                                      builder: (_) => const RegisterPage(),
                                    ),
                                  );

                                  if (registeredUser != null &&
                                      registeredUser.isNotEmpty) {
                                    usernameController.text = registeredUser;
                                    passwordController.clear();
                                  }
                                },
                                child: const Text(
                                  'Daftar Akun',
                                  style: TextStyle(
                                    color: AppColors.primaryDark,
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.bold,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(height: 24),
                  const Text(
                    'JEJAKKU • Telemetri & Keamanan Kendaraan ESP32',
                    style: TextStyle(fontSize: 11, color: AppColors.textMuted),
                  ),
                  const SizedBox(height: 20),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
